//! Writes `_sandbox/compare.html`: every formula with the size the renderer reports and what the browser measures.
//! Run with `cargo run --example compare`, then open the page in each browser.

use mathjax_lib::{MathML, Package, Parser, Render, STIX_TWO_MATH, font_face_css};
use std::fmt::Write;

const FORMULAS: &[(&str, bool)] = &[
    ("x", false),
    ("f(x)=x^2+1", false),
    ("a+b-c=d, \\quad -a\\cdot b", false),
    ("\\frac{1}{2}", false),
    ("\\frac{a+b}{c}+{\\textstyle\\frac{a}{b}}", false),
    ("\\frac{\\frac{1}{x}+1}{y-1}", false),
    ("{a \\over b}\\quad{n \\choose k}\\quad{a \\atop b}", false),
    ("\\sqrt{x}\\quad\\sqrt[3]{x+1}\\quad\\sqrt{\\frac{a}{b}}", false),
    ("\\sqrt[\\uproot{3}\\leftroot{-2}n]{x}", false),
    ("x_1^2\\quad x_{i,j}\\quad e^{-x^2}\\quad x^{y^{z^w}}\\quad f''", false),
    ("\\sum_{i=1}^{n} i^2", false),
    ("\\sum_{i=1}^{n} i^2", true),
    ("\\int_0^\\infty e^{-x}\\,dx\\quad\\oint_C f", false),
    ("\\lim_{x\\to 0}\\frac{\\sin x}{x}", false),
    ("\\lim_{x\\to 0}\\frac{\\sin x}{x}", true),
    ("\\prod_{k=1}^{m} a_k\\quad\\bigcup_{i} A_i", false),
    ("\\hat{x}\\,\\bar{y}\\,\\vec{v}\\,\\tilde{a}\\,\\dot{x}\\,\\ddot{x}", false),
    ("\\widehat{xyz}\\quad\\widetilde{ab}\\quad\\overline{a+b}\\quad\\underline{c}", false),
    ("\\overbrace{a+b}^{n}\\quad\\underbrace{c+d}_{m}", false),
    ("\\left(\\frac{a}{b}\\right)\\left[\\int_0^1 f\\right]\\left\\{x\\middle|x>0\\right\\}", false),
    ("\\big(\\Big(\\bigg(\\Bigg(x\\Bigg)\\bigg)\\Big)\\big)", false),
    ("\\left.\\frac{df}{dx}\\right|_{x=0}", false),
    ("\\matrix{a&b\\cr c&d}\\quad\\pmatrix{1&2\\cr 3&4}", false),
    ("\\cases{x & x>0\\cr -x & \\text{otherwise}}", false),
    ("\\begin{array}{c|cc}\\hline a&b&c\\\\\\hline d&e&f\\\\\\hline\\end{array}", false),
    ("\\begin{array}{c:c}a&b\\\\\\hdashline c&d\\end{array}", false),
    ("\\begin{array}[t]{c}1\\\\2\\end{array}x\\begin{array}[b]{c}1\\\\2\\end{array}", false),
    ("\\matrix{\\hfill a&b\\hfill\\cr ccc&ddd}", false),
    ("\\begin{eqnarray}a&=&b+c\\label{e1}\\\\d&=&e\\nonumber\\\\f&=&g\\end{eqnarray}", false),
    ("\\begin{equation}E=mc^2\\label{em}\\end{equation}", false),
    ("\\eqalign{a&=b+c\\cr d&=e}\\quad\\displaylines{a\\cr bbb}", false),
    ("\\fbox{a+b}\\quad\\boxed{x^2}\\quad\\framebox[3em][l]{x}\\quad\\makebox[3em][r]{y}", false),
    ("\\vcenter{x}\\quad\\parbox[m]{4em}{text}", false),
    ("\\phantom{x}a\\quad\\hphantom{xx}b\\quad\\vphantom{\\frac12}c\\quad\\smash{\\frac12}", false),
    ("\\llap{xx}y\\quad\\rlap{xx}y\\quad\\raise 3pt x\\lower 3pt y\\quad\\moveleft 3pt x", false),
    ("\\rule{1em}{0.5em}\\quad\\rule[-2pt]{2em}{1pt}\\quad\\Space{1em}{1em}{1em}x", false),
    ("a\\,b\\:c\\;d\\quad e\\qquad f\\!g\\kern-3pt h", false),
    ("\\mathchoice{D}{T}{S}{SS}\\quad x^{\\mathchoice{D}{T}{S}{SS}}", false),
    ("\\displaystyle\\frac12\\textstyle\\frac12\\scriptstyle x\\scriptscriptstyle y", false),
    ("\\tiny a\\small b\\large c\\Large d\\Huge e", false),
    ("\\not=\\quad\\not\\subset\\quad\\not{ab}", false),
    ("\\text{if } x>0,\\ \\textbf{bold}\\ \\textit{it}", false),
    ("\\mathbf{A}\\mathbb{R}\\mathfrak{g}\\mathcal{L}\\mathsf{s}\\mathtt{t}\\mathit{fi}", false),
    ("\\alpha\\beta\\Gamma\\Delta\\partial\\nabla\\infty\\hbar", false),
    ("\\mmlToken{mi}[mathvariant=\"bold\"]{x}\\mmlToken{mo}{+}\\mmlToken{mspace}[width=\"1em\"]{}y", false),
    ("a\\nonscript\\;b\\quad x^{a\\nonscript\\;b}", false),
    ("a+b\\\\c+d+e", false),
    ("\\begin{indentalign}[1em][2em]{l}aaa\\\\bb\\\\c\\end{indentalign}", false),
    ("\\stackrel{def}{=}\\quad\\overset{a}{b}\\quad\\underset{c}{d}\\quad\\buildrel a \\over \\rightarrow", false),
    ("\\mathop{\\rm lim}\\limits_{n}x_n\\quad\\sin x\\cos y\\quad\\log_2 n\\quad x\\bmod y\\quad\\pmod{n}", false),
    ("\\matrix{\\breakAlign{c}{t}a&\\frac{1}{2}}", false),
    ("\\ref{e1}, \\ref{em}, \\ref{none}", false),
    ("\\theta = \\operatorname{arctg}\\frac{a}{b}\\quad\\operatorname*{argmax}_x f(x)", false),
    ("\\binom{n}{k}\\quad\\dfrac{1}{2}\\quad\\cfrac[l]{1}{1+\\cfrac{1}{x}}", false),
    ("A\\xrightarrow[below]{above}B\\quad\\sideset{_1^2}{_3^4}\\sum_{k}", false),
    ("\\begin{align}a&=b\\\\c&=d\\tag{*}\\end{align}", false),
    ("\\begin{pmatrix}1&2\\\\3&4\\end{pmatrix}\\begin{cases}1&x>0\\\\0&x\\le0\\end{cases}", false),
    ("\\begin{multline}a+b\\\\\\shoveleft{c}+d\\\\e+f\\end{multline}", false),
];

fn main() {
    let mut rows = String::new();
    let parser = Parser::new(&[Package::Ams]);
    for (i, (tex, inline)) in FORMULAS.iter().enumerate() {
        let renderer = if *inline { MathML::inline() } else { MathML::new() };
        let cells = match parser.parse(tex) {
            Ok(nodes) => match renderer.render(&nodes) {
                Ok(r) => {
                    let missing: String = r.missing.iter().map(|c| format!("U+{:04X} ", *c as u32)).collect();
                    format!(
                        "<td class=\"f\">{0}</td><td class=\"f nat\">{0}</td><td class=\"pred\">{1:.4} × {2:.4} + {3:.4}{4}</td><td class=\"outer\"></td><td class=\"natural\"></td>",
                        r.data,
                        r.width,
                        r.height,
                        r.depth,
                        if missing.is_empty() { String::new() } else { format!("<br><b>нет глифов: {missing}</b>") }
                    )
                }
                Err(e) => format!("<td colspan=\"5\">render error: {e:?}</td>"),
            },
            Err(e) => format!("<td colspan=\"5\">parse error: {e}</td>"),
        };
        let mode = if *inline { "inline" } else { "block" };
        writeln!(rows, "<tr><td>{}</td><td><code>{}</code><br><small>{mode}</small></td>{cells}</tr>", i + 1, html(tex)).unwrap();
    }
    let page = format!(
        "<!DOCTYPE html><html lang=\"ru\"><head><meta charset=\"utf-8\"><title>MathML: сверка размеров</title><style>{}{STYLE}</style></head><body>{HEADER}<table><thead><tr><th>#</th><th>TeX</th><th>Формула (с обёрткой)</th><th>Без обёртки</th><th>Rust, em<br>w × h + d</th><th>Обёртка в браузере, em<br>Δ px</th><th>Содержимое без обёртки, em<br>Δ px</th></tr></thead><tbody>{rows}</tbody></table><script>{SCRIPT}</script></body></html>",
        font_face_css(&STIX_TWO_MATH, "../assets/fonts/STIXTwoMath-Regular.woff2")
    );
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/_sandbox/compare.html");
    std::fs::write(path, page).expect("write compare.html");
    println!("wrote {path}");
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

const STYLE: &str = "
body{font:14px/1.4 system-ui,sans-serif;margin:24px;color:#222}
table{border-collapse:collapse}
td,th{border:1px solid #ccc;padding:6px 8px;vertical-align:middle;text-align:left}
td.f{font-size:32px;position:relative;padding:16px 24px;min-width:120px}
td.nat{opacity:.85}
.box{position:absolute;outline:1px dashed #d00;pointer-events:none}
.ok{background:#e6f4ea}.bad{background:#fce8e6}
code{white-space:pre-wrap;word-break:break-all}
#env{background:#f4f4f4;padding:8px}
";

const HEADER: &str = "
<h1>Сверка размеров MathML</h1>
<p id=\"env\">Загрузка…</p>
<p id=\"summary\"></p>
<p><button id=\"copy\">Скопировать результат (JSON)</button></p>
<ul>
<li><b>Обёртка в браузере</b>: внешний <code>mpadded</code>, его размер задан явно. Должен совпадать с Rust до округления (|Δ| ≤ 0.5px), иначе это ошибка вывода.</li>
<li><b>Содержимое без обёртки</b>: та же формула, у которой <code>mpadded</code> заменён на <code>mrow</code>, то есть естественная раскладка браузера. Δ здесь показывает, насколько модель в Rust расходится с движком.</li>
<li>Красная пунктирная рамка — бокс, посчитанный в Rust. В колонке «Без обёртки» содержимое не должно выходить за неё и не должно оставлять заметных пустот.</li>
</ul>
";

const SCRIPT: &str = r#"
const NS = 'http://www.w3.org/1998/Math/MathML';
const TOL = 0.5;
function unwrap(math) {
  const pad = math.querySelector(':scope > mpadded');
  const row = document.createElementNS(NS, 'mrow');
  while (pad.firstChild) row.appendChild(pad.firstChild);
  pad.replaceWith(row);
}
function measure(math) {
  const el = math.firstElementChild;
  const probe = document.createElementNS(NS, 'mspace');
  math.insertBefore(probe, el);
  const base = probe.getBoundingClientRect().top;
  const r = el.getBoundingClientRect();
  probe.remove();
  return { left: r.left, base, w: r.width, h: base - r.top, d: r.bottom - base };
}
function overlay(cell, m, pred, fs) {
  const c = cell.getBoundingClientRect();
  const box = document.createElement('div');
  box.className = 'box';
  box.style.left = (m.left - c.left) + 'px';
  box.style.top = (m.base - pred.h * fs - c.top) + 'px';
  box.style.width = (pred.w * fs) + 'px';
  box.style.height = ((pred.h + pred.d) * fs) + 'px';
  cell.appendChild(box);
}
function report(cell, m, pred, fs) {
  const dw = m.w - pred.w * fs, dh = m.h - pred.h * fs, dd = m.d - pred.d * fs;
  const ok = Math.max(Math.abs(dw), Math.abs(dh), Math.abs(dd)) <= TOL;
  cell.className += ok ? ' ok' : ' bad';
  cell.innerHTML = `${(m.w / fs).toFixed(4)} × ${(m.h / fs).toFixed(4)} + ${(m.d / fs).toFixed(4)}<br><small>Δ ${dw.toFixed(2)} / ${dh.toFixed(2)} / ${dd.toFixed(2)}</small>`;
  return { ok, dw, dh, dd };
}
document.fonts.ready.then(() => {
  const loaded = document.fonts.check('16px "STIX Two Math"');
  document.getElementById('env').innerHTML = `${navigator.userAgent}<br>STIX Two Math загружен: <b>${loaded ? 'да' : 'НЕТ, результаты недостоверны'}</b>, devicePixelRatio ${devicePixelRatio}`;
  const results = [];
  let okOuter = 0, okNatural = 0, total = 0;
  for (const tr of document.querySelectorAll('tbody tr')) {
    const pred = tr.querySelector('.pred');
    if (!pred) continue;
    const [w, h, d] = pred.textContent.split(/[×+]/).map(parseFloat);
    const p = { w, h, d };
    const [wrapped, natural] = tr.querySelectorAll('td.f math');
    unwrap(natural);
    const fs = parseFloat(getComputedStyle(wrapped).fontSize);
    const mo = measure(wrapped), mn = measure(natural);
    overlay(wrapped.parentElement, mo, p, fs);
    overlay(natural.parentElement, mn, p, fs);
    const ro = report(tr.querySelector('.outer'), mo, p, fs);
    const rn = report(tr.querySelector('.natural'), mn, p, fs);
    total++; okOuter += ro.ok; okNatural += rn.ok;
    results.push({ n: +tr.cells[0].textContent, tex: tr.cells[1].querySelector('code').textContent, pred: p, outer: ro, natural: rn });
  }
  document.getElementById('summary').innerHTML = `Обёртка совпала: <b>${okOuter}/${total}</b>. Естественная раскладка совпала: <b>${okNatural}/${total}</b> (допуск ${TOL}px).`;
  document.getElementById('copy').onclick = () => navigator.clipboard.writeText(JSON.stringify({ ua: navigator.userAgent, fontLoaded: loaded, results }, null, 1));
});
"#;
