#let d = json("data.json")
#set page(paper: "a4", margin: 10mm)
#set text(font: ("Noto Sans", "Noto Sans Devanagari"), size: 8pt)
#grid(columns: (1fr, 1fr, 1fr), gutter: 3mm,
  ..d.items.map(i => box(width: 100%, height: 30mm, stroke: 0.4pt + luma(180), inset: 2mm, radius: 1mm,
    grid(columns: (20mm, 1fr), gutter: 2mm, align: horizon,
      image(i.number + ".svg", width: 20mm),
      [#text(10pt, weight: "bold", i.number) #if i.branch != none [ · #i.branch] \ #box(height: 7mm, clip: true, i.holder_name) \ #image(i.number + "-bar.svg", width: 100%, height: 8mm, fit: "stretch")]))))
