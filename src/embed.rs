// Copyright 2026 WritersLogic. All rights reserved.
// Licensed under the Apache License, Version 2.0 or the MIT license,
// at your option.

//! Embedding a C2PA manifest block into structured text.
//!
//! The block is placed at the beginning of the file (recommended), at the end
//! (when the first line is a shebang), immediately after an XML declaration, or
//! inside an existing front matter section. Placement determines
//! the hard-binding exclusion range; see [`crate::hardbinding`].

use crate::{codec, error::Error, extract};

const BEGIN: &str = "-----BEGIN C2PA MANIFEST-----";
const END: &str = "-----END C2PA MANIFEST-----";

/// A manifest reference to embed: either a URI to an external C2PA Manifest
/// Store (preferred) or the store itself, which is encoded as a
/// `data:application/c2pa;base64,` URI.
pub enum ManifestRef<'a> {
    /// A URI to an external C2PA Manifest Store (the preferred form).
    Url(&'a str),
    /// Raw Manifest Store bytes, embedded inline as a `data:` URI.
    Embedded(&'a [u8]),
}

impl ManifestRef<'_> {
    fn render(&self) -> String {
        match self {
            ManifestRef::Url(url) => (*url).to_string(),
            ManifestRef::Embedded(bytes) => {
                format!("data:application/c2pa;base64,{}", codec::encode(bytes))
            }
        }
    }
}

fn single_line(reference: &str, comment_prefix: &str, comment_suffix: Option<&str>) -> String {
    let suffix = comment_suffix.unwrap_or("");
    format!("{comment_prefix} {BEGIN} {reference} {END} {suffix}")
        .trim_end()
        .to_string()
}

/// Embed a manifest block using the placement the specification requires for
/// the file's shape:
///
/// - a file that already opens with a front matter section (`---` YAML or
///   `+++` TOML, closed by a matching fence) gets the multi-line block inside
///   it, and `comment_prefix`/`comment_suffix` are not used. No front matter
///   section is ever introduced into a file that lacks one;
/// - a file whose first line is a shebang (`#!`) gets the single-line block at
///   the end of the file, as [`embed_manifest_at_end`];
/// - an XML document gets the single-line block on its own line immediately
///   after the XML declaration;
/// - otherwise the single-line block becomes the first line (the recommended
///   placement).
pub fn embed_manifest(
    text: &str,
    manifest: ManifestRef<'_>,
    comment_prefix: &str,
    comment_suffix: Option<&str>,
) -> Result<String, Error> {
    validate_target(text)?;
    if let Some(fence) = existing_front_matter_fence(text) {
        return embed_front_matter(text, manifest, fence);
    }
    if text.starts_with("#!") {
        return embed_manifest_at_end(text, manifest, comment_prefix, comment_suffix);
    }
    let line = single_line(&manifest.render(), comment_prefix, comment_suffix);
    if let Some(decl_end) = xml_declaration_end(text) {
        return Ok(insert_after_xml_declaration(text, decl_end, &line));
    }
    Ok(format!("{line}\n{text}"))
}

/// The fence of a front matter section that opens the file, if there is one:
/// the first line is exactly `---` or `+++` and a later line closes it with the
/// same fence (or `...` for YAML). A lone leading `---` with no closing fence
/// is not a front matter section.
fn existing_front_matter_fence(text: &str) -> Option<&'static str> {
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let fence = match lines.next()? {
        "---" => "---",
        "+++" => "+++",
        _ => return None,
    };
    lines
        .any(|l| l == fence || (fence == "---" && l == "..."))
        .then_some(fence)
}

/// Byte offset just past the `?>` of a leading XML declaration.
fn xml_declaration_end(text: &str) -> Option<usize> {
    let rest = text.strip_prefix("<?xml")?;
    if !rest.starts_with([' ', '\t', '\r', '\n']) {
        return None;
    }
    rest.find("?>").map(|p| "<?xml".len() + p + 2)
}

fn insert_after_xml_declaration(text: &str, decl_end: usize, line: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let rest = &text[decl_end..];
    let (head, tail) = if let Some(r) = rest.strip_prefix("\r\n") {
        (&text[..decl_end + 2], r)
    } else if let Some(r) = rest.strip_prefix('\n') {
        (&text[..decl_end + 1], r)
    } else {
        // Nothing, or other content, follows the declaration on its line: the
        // block still goes on its own line.
        return if rest.is_empty() {
            format!("{text}{eol}{line}")
        } else {
            format!("{}{eol}{line}{eol}{rest}", &text[..decl_end])
        };
    };
    format!("{head}{line}{eol}{tail}")
}

/// Embed a manifest block as the last line of the file. Use this when the first
/// line is reserved by the host format (a shebang `#!/...`), so the `-----END C2PA MANIFEST-----` delimiter
/// appears on the final line as the specification requires.
///
/// The block is separated from preceding content by a single newline; if the
/// text does not already end in a line terminator one is added first.
pub fn embed_manifest_at_end(
    text: &str,
    manifest: ManifestRef<'_>,
    comment_prefix: &str,
    comment_suffix: Option<&str>,
) -> Result<String, Error> {
    validate_target(text)?;
    let line = single_line(&manifest.render(), comment_prefix, comment_suffix);
    if text.is_empty() {
        return Ok(line);
    }
    if text.ends_with('\n') {
        Ok(format!("{text}{line}"))
    } else {
        Ok(format!("{text}\n{line}"))
    }
}

/// Embed a manifest block in multi-line front matter form. `fm_delim` is the
/// host format's front matter fence (`---` for YAML, `+++` for TOML).
///
/// If `text` already opens with `fm_delim` on its first line the C2PA block is
/// inserted at the top of that existing front matter; otherwise a new front
/// matter section containing only the block is prepended. The specification
/// forbids a claim generator from introducing a front matter section into a
/// file without one, so prefer [`embed_manifest`], which never does.
pub fn embed_front_matter(
    text: &str,
    manifest: ManifestRef<'_>,
    fm_delim: &str,
) -> Result<String, Error> {
    validate_target(text)?;
    let reference = manifest.render();
    let block = format!("{BEGIN}\n{reference}\n{END}");

    // A host document's existing front-matter fence line may end in CRLF; only
    // checking the LF form here would miss it and prepend a second, bogus
    // front-matter section ahead of the real one instead of inserting into it.
    let opening_lf = format!("{fm_delim}\n");
    let opening_crlf = format!("{fm_delim}\r\n");
    if let Some(rest) = text.strip_prefix(&opening_crlf) {
        Ok(format!("{opening_crlf}{block}\r\n{rest}"))
    } else if let Some(rest) = text.strip_prefix(&opening_lf) {
        Ok(format!("{opening_lf}{block}\n{rest}"))
    } else {
        Ok(format!("{fm_delim}\n{block}\n{fm_delim}\n{text}"))
    }
}

fn validate_target(text: &str) -> Result<(), Error> {
    extract::reject_bare_cr(text.as_bytes())?;
    if extract::find_delimiter(text.as_bytes(), extract::BEGIN).is_some() {
        return Err(Error::AlreadyEmbedded);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embed_url_python() {
        let text = "print('hello')\n";
        let result = embed_manifest(
            text,
            ManifestRef::Url("https://example.com/m.c2pa"),
            "#",
            None,
        )
        .unwrap();
        assert!(result.starts_with("# -----BEGIN C2PA MANIFEST-----"));
        assert!(result.contains("https://example.com/m.c2pa"));
        assert!(result.contains("-----END C2PA MANIFEST-----"));
        assert!(result.ends_with("print('hello')\n"));
    }

    #[test]
    fn embed_url_css() {
        let result = embed_manifest(
            "body {}",
            ManifestRef::Url("https://example.com/m.c2pa"),
            "/*",
            Some("*/"),
        )
        .unwrap();
        assert!(result.starts_with("/* -----BEGIN C2PA MANIFEST-----"));
        assert!(result.contains("-----END C2PA MANIFEST----- */"));
    }

    #[test]
    fn embed_data_uri() {
        let bytes = b"test manifest";
        let result = embed_manifest("content", ManifestRef::Embedded(bytes), "#", None).unwrap();
        assert!(result.contains("data:application/c2pa;base64,"));
    }

    #[test]
    fn embed_at_end_after_shebang() {
        let text = "#!/usr/bin/env python3\nprint('hi')\n";
        let result = embed_manifest_at_end(
            text,
            ManifestRef::Url("https://example.com/m.c2pa"),
            "#",
            None,
        )
        .unwrap();
        assert!(result.starts_with("#!/usr/bin/env python3"));
        assert!(result.ends_with("-----END C2PA MANIFEST-----"));
    }

    #[test]
    fn embed_at_end_adds_newline_separator() {
        let result =
            embed_manifest_at_end("no trailing newline", ManifestRef::Url("u"), "//", None)
                .unwrap();
        assert_eq!(
            result,
            "no trailing newline\n// -----BEGIN C2PA MANIFEST----- u -----END C2PA MANIFEST-----"
        );
    }

    #[test]
    fn embed_front_matter_into_existing() {
        let text = "---\ntitle: doc\n---\nbody\n";
        let result =
            embed_front_matter(text, ManifestRef::Url("https://example.com/m.c2pa"), "---")
                .unwrap();
        assert!(result.starts_with("---\n-----BEGIN C2PA MANIFEST-----\n"));
        assert!(result.contains("\ntitle: doc\n"));
    }

    /// A CRLF-terminated existing front-matter fence must be recognized and
    /// inserted into, not mistaken for "no existing front matter" and
    /// prepended with a second, bogus front-matter section.
    #[test]
    fn embed_front_matter_into_existing_crlf() {
        let text = "---\r\ntitle: doc\r\n---\r\nbody\r\n";
        let result =
            embed_front_matter(text, ManifestRef::Url("https://example.com/m.c2pa"), "---")
                .unwrap();
        assert!(result.starts_with("---\r\n-----BEGIN C2PA MANIFEST-----\n"));
        assert!(result.contains("\r\ntitle: doc\r\n"));
        // Inserted into the existing front matter, not prepended with a second,
        // bogus one: the document still opens with exactly one fence line.
        assert!(!result.starts_with("---\r\n---\r\n"));
        assert_eq!(result.matches("-----BEGIN C2PA MANIFEST-----").count(), 1);
    }

    #[test]
    fn embed_front_matter_creates_section() {
        let result = embed_front_matter("# Heading\n", ManifestRef::Url("u"), "---").unwrap();
        assert!(result.starts_with(
            "---\n-----BEGIN C2PA MANIFEST-----\nu\n-----END C2PA MANIFEST-----\n---\n"
        ));
    }

    const U: &str = "https://example.com/m.c2pa";

    #[test]
    fn embed_manifest_goes_inside_existing_yaml_front_matter() {
        let text = "---\ntitle: doc\n---\nbody\n";
        let r = embed_manifest(text, ManifestRef::Url(U), "#", None).unwrap();
        assert_eq!(
            r,
            format!("---\n-----BEGIN C2PA MANIFEST-----\n{U}\n-----END C2PA MANIFEST-----\ntitle: doc\n---\nbody\n")
        );
    }

    #[test]
    fn embed_manifest_goes_inside_existing_toml_front_matter() {
        let text = "+++\ntitle = \"x\"\n+++\nbody\n";
        let r = embed_manifest(text, ManifestRef::Url(U), "#", None).unwrap();
        assert!(r.starts_with("+++\n-----BEGIN C2PA MANIFEST-----\n"));
        assert!(r.ends_with("title = \"x\"\n+++\nbody\n"));
    }

    /// A leading `---` with no closing fence is not a front matter section, so
    /// the single-line form is used and no fence is added.
    #[test]
    fn embed_manifest_does_not_treat_an_unclosed_fence_as_front_matter() {
        let text = "---\nbody\n";
        let r = embed_manifest(text, ManifestRef::Url(U), "#", None).unwrap();
        assert!(r.starts_with("# -----BEGIN C2PA MANIFEST-----"));
        assert!(r.ends_with("\n---\nbody\n"));
    }

    #[test]
    fn embed_manifest_never_introduces_front_matter() {
        let r = embed_manifest("# Heading\n", ManifestRef::Url(U), "#", None).unwrap();
        assert!(r.lines().all(|l| l != "---" && l != "+++"));
        assert!(r.starts_with("# -----BEGIN"));
    }

    #[test]
    fn embed_manifest_places_block_at_end_after_a_shebang() {
        let r = embed_manifest("#!/bin/sh\necho hi\n", ManifestRef::Url(U), "#", None).unwrap();
        assert!(r.starts_with("#!/bin/sh\necho hi\n# -----BEGIN"));
        assert!(r.ends_with("-----END C2PA MANIFEST-----"));
    }

    #[test]
    fn embed_manifest_places_block_after_the_xml_declaration() {
        let text = "<?xml version=\"1.0\"?>\n<rss/>\n";
        let r = embed_manifest(text, ManifestRef::Url(U), "<!--", Some("-->")).unwrap();
        assert_eq!(
            r,
            format!("<?xml version=\"1.0\"?>\n<!-- -----BEGIN C2PA MANIFEST----- {U} -----END C2PA MANIFEST----- -->\n<rss/>\n")
        );
    }

    #[test]
    fn xml_declaration_placement_handles_crlf_and_same_line_content() {
        let crlf = "<?xml version=\"1.0\"?>\r\n<a/>\r\n";
        let r = embed_manifest(crlf, ManifestRef::Url("u"), "<!--", Some("-->")).unwrap();
        assert_eq!(
            r,
            "<?xml version=\"1.0\"?>\r\n<!-- -----BEGIN C2PA MANIFEST----- u -----END C2PA MANIFEST----- -->\r\n<a/>\r\n"
        );
        let same = "<?xml version=\"1.0\"?><a/>";
        let r = embed_manifest(same, ManifestRef::Url("u"), "<!--", Some("-->")).unwrap();
        assert_eq!(
            r,
            "<?xml version=\"1.0\"?>\n<!-- -----BEGIN C2PA MANIFEST----- u -----END C2PA MANIFEST----- -->\n<a/>"
        );
        let only = embed_manifest(
            "<?xml version=\"1.0\"?>",
            ManifestRef::Url("u"),
            "<!--",
            Some("-->"),
        )
        .unwrap();
        assert!(only.ends_with("-->") && only.starts_with("<?xml version=\"1.0\"?>\n<!--"));
    }

    #[test]
    fn embedded_blocks_in_all_placements_round_trip() {
        for text in [
            "---\na: 1\n---\nbody\n",
            "#!/bin/sh\necho\n",
            "<?xml version=\"1.0\"?>\n<a/>\n",
            "plain\n",
        ] {
            let r = embed_manifest(text, ManifestRef::Url(U), "#", None).unwrap();
            assert_eq!(extract::extract_manifest(&r).unwrap().reference, U);
        }
    }

    #[test]
    fn embedding_rejects_bare_cr_and_an_existing_block() {
        assert!(matches!(
            embed_manifest("one\rtwo", ManifestRef::Url("u"), "#", None),
            Err(Error::BareCarriageReturn)
        ));
        let once = embed_manifest("body", ManifestRef::Url("u"), "#", None).unwrap();
        assert!(matches!(
            embed_manifest(&once, ManifestRef::Url("v"), "#", None),
            Err(Error::AlreadyEmbedded)
        ));
    }
}
