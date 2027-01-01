#let d = json("data.json")
#set page(paper: "a5", flipped: true, margin: 12mm)
#set text(font: ("Noto Sans", "Noto Sans Devanagari"), size: 8.5pt)
#grid(columns: (1fr, auto), [#text(13pt, weight: "bold", d.org.name) #if d.org.name_ne != none [\ #d.org.name_ne]], align(right)[#text(12pt, weight: "bold", d.title) \ No. #d.number \ #d.date])
#v(3mm)
#for r in d.rows { [#text(fill: luma(90), r.at(0)): #r.at(1) \ ] }
#v(2mm)
#table(columns: (1fr,) + d.columns.slice(1).map(c => auto), align: (x, y) => if x == 0 { left } else { right }, stroke: (x, y) => (bottom: 0.4pt + luma(190)), inset: 4pt,
  ..d.columns.map(c => strong(c)), ..d.lines.flatten().map(c => [#c]))
#d.words
#v(1fr)
#grid(columns: (1fr,) * d.signatures.len(), gutter: 10mm, ..d.signatures.map(s => [#line(length: 100%, stroke: 0.5pt) #s]))
