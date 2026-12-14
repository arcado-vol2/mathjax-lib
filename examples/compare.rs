//! Writes `_sandbox/compare.html`: every formula with the size the renderer reports and what the browser measures.
//! Run with `cargo run --example compare`, then open the page in each browser.

use mathjax_lib::{MathML, Package, Parser, Render, STIX_TWO_MATH, font_face_css};
use std::fmt::Write;

#[path = "common/formulas.rs"]
mod formulas;
use formulas::FORMULAS;

fn main() {
    let mut rows = String::new();
    let parser = Parser::new(&[Package::Ams]);
    for (i, (tex, inline)) in FORMULAS.iter().enumerate() {
        let renderer = if *inline { MathML::inline() } else { MathML::new() };
        let cells = match parser.parse(tex) {
            Ok(nodes) => match renderer.render(&nodes) {
                Ok(r) => {
                    let size = r.size.expect("MathML always has a size");
                    let missing: String = r.missing.iter().map(|c| format!("U+{:04X} ", *c as u32)).collect();
                    format!(
                        "<td class=\"f\">{0}</td><td class=\"f nat\">{0}</td><td class=\"pred\">{1:.4} × {2:.4} + {3:.4}{4}</td><td class=\"outer\"></td><td class=\"natural\"></td>",
                        r.data,
                        size.width,
                        size.height,
                        size.depth,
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
