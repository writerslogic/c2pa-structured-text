<!-- repo-header:start -->
<img src="https://github.com/writerslogic.png?size=160" alt="c2pa-structured-text logo" width="120" align="left">

<h1>c2pa-structured-text</h1>

<p><strong>C2PA manifest embedding for structured text formats using ASCII armour delimiters</strong></p>

<br clear="left">

[![CI](https://img.shields.io/github/actions/workflow/status/writerslogic/c2pa-structured-text/release.yml?style=flat-square&labelColor=20232a&branch=main&label=CI)](https://github.com/writerslogic/c2pa-structured-text/actions/workflows/release.yml) [![OpenSSF Scorecard](https://img.shields.io/ossf-scorecard/github.com/writerslogic/c2pa-structured-text?style=flat-square&labelColor=20232a&label=OpenSSF)](https://securityscorecards.dev/viewer/?uri=github.com/writerslogic/c2pa-structured-text) [![OpenSSF Best Practices](https://www.bestpractices.dev/projects/14414/badge)](https://www.bestpractices.dev/projects/14414) [![License](https://img.shields.io/github/license/writerslogic/c2pa-structured-text?style=flat-square&labelColor=20232a&color=007ec6&label=license)](https://github.com/writerslogic/c2pa-structured-text/blob/main/LICENSE-APACHE) [![Code of Conduct](https://img.shields.io/badge/code%20of%20conduct-Contributor%20Covenant%202.1-6a4c93?style=flat-square&labelColor=20232a)](https://github.com/writerslogic/c2pa-structured-text/blob/main/CODE_OF_CONDUCT.md) [![C2PA](https://img.shields.io/badge/standard-C2PA%20related-6a4c93?style=flat-square&labelColor=20232a)](https://c2pa.org/) [![GitHub Sponsors](https://img.shields.io/badge/GitHub%20Sponsors-Sponsor-EA4AAA?style=flat-square&labelColor=20232a)](https://github.com/sponsors/dcondrey) <a href="https://crates.io/crates/c2pa-structured-text"><img src="https://img.shields.io/crates/v/c2pa-structured-text.svg?style=flat-square&labelColor=20232a&color=007ec6" alt="crates.io"></a> <a href="https://docs.rs/c2pa-structured-text"><img src="https://img.shields.io/docsrs/c2pa-structured-text?style=flat-square&labelColor=20232a&color=007ec6" alt="docs.rs"></a>
[![C2PA 2.5 | Compliant](https://img.shields.io/badge/C2PA_2.5-Compliant-2ea44f?style=flat-square)](https://spec.c2pa.org/specifications/specifications/2.5/specs/C2PA_Specification.html)
<!-- repo-header:end -->

## Overview

Implements the **Embedding Manifests into Structured Text** section of the [C2PA Technical Specification](https://spec.c2pa.org/specifications/specifications/2.5/specs/C2PA_Specification.html#embedding_manifests_into_structured_text), which associates a C2PA Manifest Store with source code, configuration files, markup, and other text formats that support comment syntax or front matter conventions.

The manifest block uses fixed ASCII armour-style delimiters modelled on [RFC 4880](https://www.rfc-editor.org/rfc/rfc4880#section-6.2):

```
-----BEGIN C2PA MANIFEST----- <reference> -----END C2PA MANIFEST-----
```

This crate owns three things:

1. **Embed / Extract** — place a reference or an inline manifest as a comment or front matter block, and locate and resolve it again.
2. **Hard binding** — define and compute the exact `c2pa.hash.data` coverage for structured text, and verify it.
3. **A validation bridge** to [`c2pa-rs`](https://crates.io/crates/c2pa) for signature, trust, and assertion validation — which this crate does *not* reimplement.

> [!NOTE]
> This crate is not certified or conformance-tested by the C2PA. It implements the structured-text embedding and hard binding as specified, and delegates cryptographic validation to `c2pa-rs`.

## Quick Start

```toml
[dependencies]
c2pa-structured-text = "0.3"
```

The same crate is published for JavaScript/WebAssembly and Python, built from this source:

```bash
npm install c2pa-structured-text   # wasm-bindgen build
pip install c2pa-structured-text   # PyO3 abi3 wheel, CPython 3.9+
```

### Embed a manifest reference

```rust
use c2pa_structured_text::{embed_manifest, ManifestRef};

let signed = embed_manifest(
    "print('hello')\n",
    ManifestRef::Url("https://example.com/manifests/abc.c2pa"),
    "#",   // comment prefix
    None,  // no comment suffix
).unwrap();
// # -----BEGIN C2PA MANIFEST----- https://example.com/manifests/abc.c2pa -----END C2PA MANIFEST-----
// print('hello')
```

`embed_manifest` chooses the placement the specification requires: inside an existing YAML (`---`) or TOML (`+++`) front matter section using the multi-line form (the comment prefix is then unused; a front matter section is never introduced into a file that lacks one), at the end of the file when the first line is a shebang, on its own line immediately after an XML declaration, and otherwise as the first line. `embed_manifest_at_end` forces end placement, and `embed_front_matter` writes the multi-line form for a fence you name (it creates a section if the file has none, which the specification does not allow a claim generator to do).

### Extract a manifest reference

```rust
use c2pa_structured_text::{extract_manifest, classify_reference, Reference};

let text = "# -----BEGIN C2PA MANIFEST----- https://example.com/m.c2pa -----END C2PA MANIFEST-----
print('hello')
";
let result = extract_manifest(text).unwrap();
assert_eq!(result.reference, "https://example.com/m.c2pa");

// A `data:application/c2pa;base64,` reference decodes to the manifest bytes;
// any other `data:` URI is rejected; anything else with a URI scheme is an
// external URI.
match classify_reference(&result.reference).unwrap() {
    Reference::Url(url) => { /* fetch it */ }
    Reference::Embedded(bytes) => { /* raw JUMBF manifest store */ }
}
```

Extraction follows the specification's locating procedure: it searches the whole file in binary mode for the delimiters and does not require the block to be the first or last line or to sit inside front matter. Zero blocks, one lone delimiter, or more than one block mean no manifest was located. The reference is trimmed of only U+0020, U+0009, U+000A and U+000D.

## The Hard Binding

A structured-text manifest is bound with a `c2pa.hash.data` assertion carrying a **single exclusion range covering the entire manifest block**. The hash is computed over the **raw bytes** of the file with that range removed.

Unlike the Unicode Variation Selector method for *unstructured* text, this binding applies **no Unicode normalization**: structured text files are byte-stable on disk, and normalizing to NFC would create false mismatches for files that legitimately contain NFD content. Files must be read in binary mode, preserving exact line terminators; bare CR line endings are unsupported.

```rust
# #[cfg(feature = "hard-binding")] {
use c2pa_structured_text::hardbinding::{compute_data_hash, verify_data_hash, Algorithm};

let signed = c2pa_structured_text::embed_manifest(
    "print('hello')\n",
    c2pa_structured_text::ManifestRef::Url("https://example.com/m.c2pa"),
    "#",
    None,
).unwrap();
let data_hash = compute_data_hash(&signed, Algorithm::Sha256).unwrap();
verify_data_hash(&signed, &data_hash).unwrap();
# }
```

The exclusion-range and covered-byte primitives (`manifest_exclusion`, `hashed_bytes`) are always available and dependency-free; `compute_data_hash` / `verify_data_hash` require the `hard-binding` feature (which pulls `sha2`).

### Fragility — and the soft-binding recovery path

This is a **byte-exact** binding, and it is meant to be. Any change to the covered bytes — reformatting, re-indentation, transcoding, or an LF↔CRLF conversion outside the block — breaks it. Where durability across such transformations matters, pair it with the perceptual soft binding in [c2pa-text-binding](https://github.com/writerslogic/c2pa-text-binding), which re-associates transformed content with its provenance after the hard binding is lost. Do not treat the structured-text hard binding as robust to editing.

## Validating with c2pa-rs

Enable the `c2pa` feature to validate the signature, trust chain, and hard binding via `c2pa-rs`. This crate extracts and resolves the reference; `c2pa-rs` does the cryptography.

```rust,ignore
use c2pa_structured_text::bridge;

// Inline (data:) references are decoded automatically; URL references are
// fetched with the `remote` feature (or resolve them yourself and call
// `bridge::validate_with_manifest`).
let reader = bridge::validate(&signed, bridge::DEFAULT_FORMAT)?;
println!("{:?}", reader.validation_state());
```

## Features

| Feature | Adds | Pulls |
|---|---|---|
| *(none)* | embed, extract, exclusion-range and covered-byte primitives | — |
| `hard-binding` | `compute_data_hash` / `verify_data_hash` (SHA2-256/384/512) | `sha2` |
| `c2pa` | the `bridge` to `c2pa-rs` for signature/trust/assertion validation | `c2pa` |
| `remote` | HTTP(S) resolution of URL references in the bridge | `c2pa`, `ureq` |

No feature is enabled by default; the core API has no dependencies.

## Supported Formats

Any text format with a comment syntax or front matter convention:

| Comment Style | Formats | Example |
|---|---|---|
| `#` | Python, Ruby, Shell, YAML, TOML | `# -----BEGIN C2PA MANIFEST----- ... -----END C2PA MANIFEST-----` |
| `//` | JavaScript, TypeScript, Go, Rust, C++ | `// -----BEGIN C2PA MANIFEST----- ... -----END C2PA MANIFEST-----` |
| `--` | SQL, Lua, Haskell | `-- -----BEGIN C2PA MANIFEST----- ... -----END C2PA MANIFEST-----` |
| `/* */` | CSS, C, Java | `/* -----BEGIN C2PA MANIFEST----- ... -----END C2PA MANIFEST----- */` |
| `<!-- -->` | Markdown, XML (non-HTML) | `<!-- -----BEGIN C2PA MANIFEST----- ... -----END C2PA MANIFEST----- -->` |
| Front matter | Markdown (YAML), TOML | Multi-line form between front matter delimiters |

The crate is **format-agnostic**: it does not hard-code a fixed list of languages. Any `text/*` asset with a comment introducer or a front matter convention works — you supply the comment prefix/suffix (or front matter fence). The table above is illustrative, not exhaustive.

### Applicability and exclusions

Per the specification, the structured-text method applies to any `text/*` (or plain-text) asset **not** already covered by a format-specific embedding method, provided it has a comment syntax or front matter. WebVTT is within scope (see the WebVTT example in the specification and the specialised [c2pa-vtt](https://github.com/writerslogic/c2pa-vtt) crate). The following are **out of scope**:

| Not supported | Why | Use instead |
|---|---|---|
| JSON, CSV (and other formats with neither comment syntax nor front matter) | Nothing to carry the block | a format-specific extension point, an external manifest, or a container |
| HTML | Has its own C2PA embedding method | the HTML embedding method |
| SVG, TTML | Have their own C2PA embedding methods | the SVG / TTML methods |
| Append-only files (application logs, event logs, JSONL streams) | Covered by the append-only text method, which uses `-----BEGIN C2PA CHECKPOINT-----` sentinels | the append-only text method |

Line endings must be LF or CRLF (bare CR is rejected). When structured text is carried inside a container (MP4, PDF, ZIP), prefer embedding in the container.

## Related Crates

Part of a family of single-purpose crates, one per C2PA embedding method. Each
is standalone and independently versioned.

| Crate | Description |
|---|---|
| [c2pa-unstructured-text](https://crates.io/crates/c2pa-unstructured-text) | Unstructured text: invisible Unicode variation-selector run |
| [c2pa-html](https://crates.io/crates/c2pa-html) | HTML: `script` and `link` elements in the document head |
| [c2pa-http](https://crates.io/crates/c2pa-http) | HTTP: the `c2pa-manifest` `Link` header, with a Tower middleware |
| [c2pa-text-binding](https://crates.io/crates/c2pa-text-binding) | Soft binding and content fingerprinting for text assets |
| [c2pa-vtt](https://crates.io/crates/c2pa-vtt) | WebVTT caption and subtitle embedding |
| [c2pa-zip](https://crates.io/crates/c2pa-zip) | ZIP-based documents: EPUB, DOCX, ODT, OXPS |
| [c2pa-warc](https://crates.io/crates/c2pa-warc) | WARC web archive embedding (ISO 28500) |
| [c2pa-fonts](https://crates.io/crates/c2pa-fonts) | OpenType/TrueType (SFNT) font embedding |
| [c2pa-ml](https://crates.io/crates/c2pa-ml) | ML model containers: GGUF, SafeTensors, ONNX |
| [c2pa](https://crates.io/crates/c2pa) | Official C2PA SDK |

## Security

Found a vulnerability? Please report it privately — see [SECURITY.md](./SECURITY.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.

Built by [WritersLogic](https://writerslogic.com)
