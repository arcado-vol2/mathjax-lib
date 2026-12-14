Pure Rust mathjax renderer

Parses MathJax TeX into an IR with `mathjax_lib::Parser`:

```rust
use mathjax_lib::{Package, Parser};

let formula = Parser::new(&[Package::Ams]).parse(r"\operatorname{arctg} x")?;
let base_only = Parser::default().parse("x^2")?;
let parser = Parser::default().with_pkg(Package::Ams);
```

`base` is always included; packages added later take precedence, as in MathJax.
Implemented packages: `base`, `ams`. Adding any other package panics with `todo!`.

## Renderers

Each renderer implements `Render` and is enabled by a feature:

| Feature | Renderer | Output | `Rendered::size` |
|---|---|---|---|
| `mathml` | `MathML` | MathML Core for browsers | `Some`, in em |
| `omml` | `OMML` | Office Math for Word and PowerPoint | `None`, Office does the layout |

```rust
use mathjax_lib::{OMML, OmmlHost, Parser, Render};

let formula = Parser::default().parse(r"\frac{a}{b}")?;
let display = OMML::new(OmmlHost::Word, 11.0).render(&formula)?.data;
let inline = OMML::inline(OmmlHost::PowerPoint, 18.0).render(&formula)?.data;
```

The second argument is the font size in points; it is written on every run.

- Word: insert the result into a `w:p`. It is `m:oMathPara` for display and `m:oMath` for inline formulas.
- PowerPoint: insert the result (`a14:m`) into an `a:p`. The shape has to be wrapped in `mc:AlternateContent`
  with `Requires="a14"`, see `examples/omml.rs`.
  PowerPoint shows a formula that is alone in its paragraph as display, so use `OMML::inline` only next to text.

`cargo run --example omml --features omml` writes sample files to `_sandbox/`.

### OMML approximations

OMML has no equivalent for some TeX constructs:

- Dropped: `\raise`, `\lower`, `\moveleft`, `\moveright`, `\uproot`, `\leftroot`, negative spaces, fraction bar thickness,
  box widths, extra row gaps, alignment of single cells (`\hfill`, `\shoveleft`, first and last `multline` rows).
- Spaces are rounded to Unicode spaces; spacing between atoms is left to Office.
- `\rule` is drawn with block characters.
- Column lines are stretched bars, an inner `\hline` is a border under each cell, dashed lines are solid.
- Equation numbers use the native `#` alignment only in Word, if the equation is the whole display formula.
  Otherwise they follow the equation after a gap. Left tags are placed on the right.
- `\ref` is plain text.
- `\llap` overlaps to the right, as `\rlap`.
- PowerPoint ignores some OMML properties, so there `\big` delimiters are enlarged characters, `\not` on a group strikes
  only its first character, `\vphantom` is dropped, `\smash`, `\llap` and `\rlap` keep the size of their content,
  bottom aligned arrays are centered, and so are the columns of tables with lines or a centered column.
- `\mmlToken{mglyph}` returns `RenderError::Unsupported`.

## Generated files

The repository ships already generated tables, so building the library needs nothing else.
Regenerate them only if you change the generators or update the sources.

| File | Command | Source |
|---|---|---|
| `src/packages/base.rs` | `cargo xtask gen-syntax` | `refs/MathJax-src/ts/input/tex/base/BaseMappings.ts` |
| `src/packages/ams.rs` | `cargo xtask gen-syntax` | `refs/MathJax-src/ts/input/tex/ams/AmsMappings.ts` |
| `src/render/opdict.rs` | `cargo xtask gen-opdict` | `refs/MathJax-src/ts/core/MmlTree/OperatorDictionary.ts` |
| `src/render/fonts/stix_two_math.rs` | `cargo xtask gen-font assets/fonts/STIXTwoMath-Regular.otf` | STIX Two Math font |

MathJax sources are the git submodule `refs/MathJax-src`
([mathjax/MathJax-src](https://github.com/mathjax/MathJax-src), tag `4.1.3`), not fetched by default:

```
git submodule update --init --depth 1
cargo xtask gen-syntax           # regenerate
cargo xtask gen-syntax --check   # fail if a generated file is outdated
```

The font is not stored in the repository. Download `STIXTwoMath-Regular.otf`
(and `STIXTwoMath-Regular.woff2` for `cargo run --example compare`) from
[stipub/stixfonts](https://github.com/stipub/stixfonts) into `assets/fonts/`.
Its license is `assets/fonts/OFL.txt`.

Manual MathJax handlers are implemented one function per handler: `BaseMethods` in `src/handlers.rs`,
`AmsMethods` in `src/handlers/ams.rs`.
