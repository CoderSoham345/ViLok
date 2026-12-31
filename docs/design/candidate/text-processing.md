# Candidate text processing surfaces

The three independent opt-in Cargo features below expose pure library calls through the existing checked library-call syntax. They are prototypes, not approved default language additions. Each feature requires `candidate-library`; the default build does not enable them.

| Feature | Functions (inputs -> result) |
| --- | --- |
| `candidate-pattern-matching` | `pattern.matches(text, pattern) -> boolean`; `pattern.find(text, pattern) -> number`; `pattern.count(text, pattern) -> number`; `pattern.extract(text, pattern) -> text list`; `pattern.replace(text, pattern, replacement) -> text` |
| `candidate-uri-utils` | `uri.percent_encode(text) -> text`; `uri.percent_decode(text) -> text`; `uri.scheme(uri) -> text`, `uri.authority(uri) -> text`, `uri.path(uri) -> text`, `uri.query(uri) -> text`, `uri.fragment(uri) -> text`; `uri.parse_components(uri) -> text list`; `uri.build(scheme, authority, path, query, fragment) -> text`; `uri.parse_query_keys(query) -> text list`; `uri.parse_query_values(query) -> text list`; `uri.build_query(keys, values) -> text` |
| `candidate-markup-data` | `markup.root_name(document) -> text`; `markup.count_elements(document, tag) -> number`; `markup.extract_texts(document, tag) -> text list`; `markup.extract_attrs(document, tag, attr) -> text list`; `markup.extract_children_text(document, parent, child) -> text list` |

Runnable examples:

- `cargo run --locked --features candidate-pattern-matching -- run docs/design/candidate/pattern_filter_example.vilok`
- `cargo run --locked --features candidate-uri-utils -- run docs/design/candidate/uri_query_example.vilok`
- `cargo run --locked --features candidate-markup-data -- run docs/design/candidate/markup_catalog_example.vilok`

Pattern operations support Unicode scalar literals, wildcard tokens, bounded character classes and explicitly supported escapes, not general regular expressions. Find returns a one-based scalar index, or zero; count/extract/replace use leftmost shortest non-overlapping matches. Empty matches advance one scalar. Replacement is literal. Existing `text.matches` is unchanged.

URI operations parse/build text offline, preserve query pair order and duplicate keys, and do not perform network requests or URL trust decisions. Components are returned in scheme, authority, path, query, fragment order. Percent decoding uses UTF-8 and treats plus literally. This is a bounded subset, not a full URL standard implementation.

Markup is a single-root XML-like subset. Extraction is document-order; text is direct element text and direct child extraction does not search arbitrary descendants. DTDs, custom entities, comments, CDATA, processing instructions and external resources are refused. There is no filesystem or network access.

Inputs and outputs are bounded by existing text/list limits, candidate pattern or markup caps, and the shared host work budget. Pattern matching charges the executed matcher steps, class-item visits and output work; markup charges parsing and traversal steps, including attribute comparisons and extraction. Invalid operations still consume the work used on their inputs; resource limit failures are uncatchable and no partial list/value is returned. The candidate bridges add no dependencies, permissions, dynamic loading or new grammar.

Feature-specific native CLI and shared playground engine tests run with the individual flags, all features, and defaults (which reject candidate calls). Approval and browser UI exposure remain separate decisions.
