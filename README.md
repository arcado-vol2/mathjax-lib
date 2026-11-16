Pure Rust mathjax renderer

Parses MathJax base TeX into an IR (`mathjax_lib::parse`).

The command tables in `src/BaseMapSyntax.rs` are generated from MathJax's
`BaseMappings.ts` (git submodule in `refs/MathJax-src`):

```
git submodule update --init
cargo xtask gen-syntax           # regenerate
cargo xtask gen-syntax --check   # fail if the generated file is outdated
```

Manual MathJax handlers are implemented in `src/handlers.rs`, one function per handler.
