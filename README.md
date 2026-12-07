Pure Rust mathjax renderer

Parses MathJax base TeX into an IR (`mathjax_lib::parse`).

## Generated files

The repository ships already generated tables, so building the library needs nothing else.
Regenerate them only if you change the generators or update the sources.

| File | Command | Source |
|---|---|---|
| `src/BaseMapSyntax.rs` | `cargo xtask gen-syntax` | `refs/MathJax-src/ts/input/tex/base/BaseMappings.ts` |
| `src/render/opdict.rs` | `cargo xtask gen-opdict` | `refs/MathJax-src/ts/core/MmlTree/OperatorDictionary.ts` |
| `src/render/fonts/stix_two_math.rs` | `cargo xtask gen-font assets/fonts/STIXTwoMath-Regular.otf` | STIX Two Math font |

MathJax sources are the git submodule `refs/MathJax-src`
([mathjax/MathJax-src](https://github.com/mathjax/MathJax-src), tag `4.1.3`), not fetched by default:

```
git submodule update --init --depth 1
cargo xtask gen-syntax           # regenerate
cargo xtask gen-syntax --check   # fail if the generated file is outdated
```

The font is not stored in the repository. Download `STIXTwoMath-Regular.otf`
(and `STIXTwoMath-Regular.woff2` for `cargo run --example compare`) from
[stipub/stixfonts](https://github.com/stipub/stixfonts) into `assets/fonts/`.
Its license is `assets/fonts/OFL.txt`.

Manual MathJax handlers are implemented in `src/handlers.rs`, one function per handler.
