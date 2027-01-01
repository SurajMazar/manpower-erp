#let d = json("data.json")
#set text(font: ("Noto Sans", "Noto Sans Devanagari"), size: 10pt)
#let mark = if d.watermark != "" { place(center + horizon, rotate(-35deg, text(44pt, fill: rgb(120, 120, 120, 60), d.watermark))) }
#set page(paper: "a4", margin: 18mm)
#text(18pt, weight: "bold", d.title)

Prepared #d.made

#v(6mm)
#table(columns: (auto, 1fr, auto, auto), stroke: (x, y) => (bottom: 0.4pt + luma(200)),
  [*No.*], [*Document*], [*Type*], [*Pages*],
  ..d.parts.enumerate().map(((i, p)) => ([#(i + 1)], [#p.title], [#p.type], [#p.pages])).flatten())
#set page(margin: 8mm, foreground: mark)
#for p in d.parts {
  for n in range(p.pages) {
    pagebreak()
    align(center + horizon, if p.pdf { image(p.file, page: n + 1, width: 100%, height: 100%, fit: "contain") } else { image(p.file, width: 100%, height: 100%, fit: "contain") })
  }
}
