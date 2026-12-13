// @name: Classic
// @kind: resume
// @api: 1
// @description: Centered serif header with traditional section rules
#import "/lib.typ": *

#let render(data, style) = {
  let accent = parse-accent(style.accent)
  let sp = clamp-sp(style.density)
  let base-size = 9.4pt

  set page(
    paper: resolve-paper(style.paper),
    margin: (
      x: 0.52in,
      y: scale-margin-y(0.42in, sp),
    ),
  )
  set text(
    font: resolve-font(style.font, ("New Computer Modern", "Libertinus Serif")),
    size: base-size,
    fill: luma(30),
  )
  let lead = scale-leading(0.52em, sp)
  set par(
    leading: lead,
    spacing: lead + 0.4em * sp,
  )

  let chips = contact-chips(data.contact, order: "default", underline-links: false)

  block(
    breakable: false,
    above: 0pt,
    below: 0.55em * sp,
    width: 100%,
    inset: (bottom: 0.42em * sp),
    stroke: (bottom: 1.4pt + accent),
  )[
    #set block(spacing: 0.28em * sp)
    #set par(spacing: 0.28em * sp)
    #align(center)[
      #text(size: 2.0em, weight: "bold", tracking: 0.06em, fill: luma(18))[#upper(data.contact.full_name)]
      #if data.title != "" {
        v(0.28em * sp)
        text(size: 1.05em, style: "italic", fill: accent)[#data.title]
      }
    ]
    #if chips.len() > 0 {
      v(0.34em * sp)
      render-contact-block(
        chips,
        sep: "  |  ",
        sep-fill: luma(155),
        text-size: 0.87em,
        text-fill: luma(75),
        align-mode: center,
        line-gap: 0.14em * sp,
      )
    }
  ]

  let heading-fn(title) = {
    block(
      sticky: true,
      above: 0.82em * sp,
      below: 0.38em * sp,
      width: 100%,
      inset: (bottom: 2.5pt),
      stroke: (bottom: 0.6pt + accent.lighten(45%)),
    )[
      #text(size: 0.92em, weight: "bold", tracking: 0.16em, fill: accent)[#upper(title)]
    ]
  }

  let two-col = style.columns == "2"
  let body = render-sections(
    data,
    accent,
    heading-fn,
    compact: false,
    sp: sp,
    variant: "classic",
    in-columns: two-col,
  )
  if two-col {
    columns(2, gutter: 1.5em)[#body]
  } else {
    body
  }
}
