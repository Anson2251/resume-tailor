// @name: Modern
// @kind: resume
// @api: 1
// @description: Full-bleed accent banner header with pill skills and crisp typography
#import "/lib.typ": *

#let render(data, style) = {
  let accent = parse-accent(style.accent)
  let sp = clamp-sp(style.density)
  let base-size = 9.3pt
  let margin-x = 0.52in
  let margin-y = scale-margin-y(0.42in, sp)

  let two-col = style.columns == "2"
  let main-ids = ("experience", "projects")
  let sidebar-secs = if two-col {
    data.sections.filter(s => s.visible and not main-ids.contains(s.id) and (if s.id == "summary" { data.summary != "" } else { s.items.filter(it => it.visible).len() > 0 }))
  } else { () }
  let main-secs = if two-col {
    data.sections.filter(s => s.visible and main-ids.contains(s.id) and s.items.filter(it => it.visible).len() > 0)
  } else { () }
  let use-sidebar = two-col and sidebar-secs.len() > 0 and main-secs.len() > 0
  let sidebar-tint = color.mix((accent, 6%), (white, 94%))
  let divider-color = color.mix((accent, 22%), (white, 78%))

  set page(
    paper: resolve-paper(style.paper),
    margin: (x: margin-x, y: margin-y),
    background: if use-sidebar {
      grid(
        columns: (margin-x, 1fr, margin-x),
        rows: (100%,),
        grid.cell(fill: sidebar-tint)[],
        grid(
          columns: (33%, 1fr),
          rows: (100%,),
          grid.cell(fill: sidebar-tint)[],
          grid.vline(stroke: 0.6pt + divider-color),
          [],
        ),
        [],
      )
    } else {
      none
    },
  )
  set text(
    font: resolve-font(style.font, ("Source Sans 3", "Libertinus Sans")),
    size: base-size,
    fill: luma(35),
  )
  let lead = scale-leading(0.5em, sp)
  set par(
    leading: lead,
    spacing: lead + 0.38em * sp,
  )

  let all-chips = contact-chips(
    data.contact,
    order: "default",
    underline-links: false,
    link-fill: white.darken(8%),
  )

  // Full-bleed accent header banner extending to left, top, and right page edges
  pad(x: -margin-x, top: -margin-y, bottom: 0pt)[
    #block(
      breakable: false,
      above: 0pt,
      below: 0.58em * sp,
      width: 100%,
      fill: accent,
      inset: (x: margin-x, top: margin-y + 0.12em * sp, bottom: 0.72em * sp),
    )[
      #set block(spacing: 0.28em * sp)
      #set par(spacing: 0.28em * sp)
      #set text(fill: white)
      #text(size: 1.95em, weight: "bold", tracking: -0.01em)[#data.contact.full_name]
      #if data.title != "" {
        v(0.28em * sp)
        text(size: 1.05em, weight: "medium", fill: white.darken(8%))[#data.title]
      }
      #if all-chips.len() > 0 {
        v(0.48em * sp)
        render-contact-block(
          all-chips,
          sep: "  ·  ",
          sep-fill: white.darken(30%),
          text-size: 0.86em,
          text-fill: white.darken(10%),
          align-mode: left,
          line-gap: 0.36em * sp,
        )
      }
    ]
  ]

  let heading-fn(title) = {
    block(
      sticky: true,
      above: 0.78em * sp,
      below: 0.34em * sp,
      width: 100%,
    )[
      #box(fill: accent, width: 2.5pt, height: 0.85em, radius: 1pt, baseline: 12%)
      #h(0.42em)
      #text(size: 0.9em, weight: "bold", tracking: 0.14em, fill: accent)[#upper(title)]
    ]
  }

  if use-sidebar {
    let sidebar-data = (
      contact: data.contact,
      title: data.title,
      summary: data.summary,
      sections: sidebar-secs,
    )
    let main-data = (
      contact: data.contact,
      title: data.title,
      summary: "",
      sections: main-secs,
    )
    let sidebar-sp = calc.min(1.5, sp * 1.22)
    let sidebar-heading-fn(title) = {
      block(
        sticky: true,
        above: 1.45em * sidebar-sp,
        below: 0.52em * sidebar-sp,
        width: 100%,
      )[
        #box(fill: accent, width: 2.5pt, height: 0.85em, radius: 1pt, baseline: 12%)
        #h(0.42em)
        #text(size: 0.9em, weight: "bold", tracking: 0.14em, fill: accent)[#upper(title)]
      ]
    }

    grid(
      columns: (33%, 1fr),
      column-gutter: 0pt,
      align: top,
      inset: (x, _) => if x == 0 {
        (right: 1.05em, top: 0.15em)
      } else {
        (left: 1.25em, top: 0.15em)
      },
      render-sections(
        sidebar-data,
        accent,
        sidebar-heading-fn,
        compact: false,
        sp: sidebar-sp,
        variant: "modern",
        in-columns: true,
      ),
      render-sections(
        main-data,
        accent,
        heading-fn,
        compact: false,
        sp: sp,
        variant: "modern",
        in-columns: false,
      ),
    )
  } else {
    render-sections(
      data,
      accent,
      heading-fn,
      compact: false,
      sp: sp,
      variant: "modern",
      in-columns: false,
    )
  }
}
