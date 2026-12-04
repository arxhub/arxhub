The LR runtime, parse error type, JSON tables, and Markdown inline parser come from
[codemirror-rs at revision 4af494c](https://github.com/narumiruna/codemirror-rs/tree/4af494c01ecb51c699841306d67d19803aee6752). The JSON
tables are from @lezer/json 1.0.3. The block parser follows the block rules of
@lezer/markdown 1.6.3 and keeps original UTF-8 byte positions, including CRLF.
See LICENSE, LICENSE-json and LICENSE-markdown for upstream notices.
