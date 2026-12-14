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

  set page(
    paper: resolve-paper(style.paper),
    margin: (x: margin-x, y: margin-y),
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

  let two-col = style.columns == "2"
  let body = render-sections(
    data,
    accent,
    heading-fn,
    compact: false,
    sp: sp,
    variant: "modern",
    in-columns: two-col,
  )
  if two-col {
    columns(2, gutter: 1.45em)[#body]
  } else {
    body
  }
}
