#let d = json("data.json")
#set page(paper: "a4", flipped: d.columns.len() > 6, margin: (x: 12mm, top: 14mm, bottom: 16mm),
  footer: context [#set text(7.5pt, fill: luma(100)); #d.footer #h(1fr) #counter(page).display("1 / 1", both: true)])
#set text(font: ("Noto Sans", "Noto Sans Devanagari"), size: 8pt)
#text(13pt, weight: "bold", d.org.name) #if d.org.name_ne != none [ · #d.org.name_ne]
#v(1mm)
#text(11pt, weight: "bold", d.title) #h(1fr) #d.subtitle
#v(2mm)
#table(columns: d.columns.map(c => if c.numeric { auto } else { 1fr }), align: (x, y) => if d.columns.at(x).numeric { right } else { left },
  stroke: (x, y) => (bottom: if y == 0 { 0.8pt } else { 0.3pt + luma(200) }), inset: (x: 3pt, y: 3.5pt),
  table.header(..d.columns.map(c => strong(c.label))),
  ..d.rows.map(r => r.cells.map(c => if r.bold { strong[#c] } else { [#c] })).flatten())
#if d.rows.len() == 0 [No entries for this selection.]
