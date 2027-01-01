#let d = json("data.json")
#set page(paper: "a5", flipped: true, margin: 14mm)
#set text(font: ("Noto Sans", "Noto Sans Devanagari"), size: 9pt)
#grid(columns: (1fr, auto), align: (left, right),
  [#text(13pt, weight: "bold", d.org.name) #if d.org.name_ne != none [\ #d.org.name_ne]
   #v(2mm) #text(12pt, weight: "bold", d.title) \ No. #d.number],
  image("qr.svg", width: 22mm))
#v(3mm)
#table(columns: (38mm, 1fr), stroke: (x, y) => (bottom: 0.4pt + luma(200)), inset: (x: 0pt, y: 4pt),
  ..d.rows.filter(r => r.at(1) != none).map(r => (text(fill: luma(90), r.at(0)), [#r.at(1)])).flatten())
#v(3mm)
#d.note
#v(1fr)
#grid(columns: (1fr, 1fr), gutter: 20mm, ..d.signatures.map(s => [#line(length: 100%, stroke: 0.5pt) #s]))
