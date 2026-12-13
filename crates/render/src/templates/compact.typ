// @name: Compact
// @kind: resume
// @api: 1
// @description: High-density single-page engineering resume (Jake's Resume style)
#import "/lib.typ": *

#let render(data, style) = {
  let accent = parse-accent(style.accent)
  let sp = clamp-sp(style.density)
  let base-size = 9.4pt

  set page(
    paper: resolve-paper(style.paper),
    margin: (
      x: 0.45in,
      y: scale-margin-y(0.38in, sp),
    ),
  )
  set text(
    font: resolve-font(style.font, ("New Computer Modern", "Libertinus Serif")),
    size: base-size,
    fill: luma(20),
  )
  let lead = scale-leading(0.46em, sp)
  set par(
    leading: lead,
    spacing: lead + 0.32em * sp,
  )

  let chips = contact-chips(data.contact, order: "compact", underline-links: true)

  // Centered Jake's-style header: compact, crisp, strictly <= 2 contact lines
  block(breakable: false, above: 0pt, below: 0.45em * sp, width: 100%)[
    #set block(spacing: 0.25em * sp)
    #set par(spacing: 0.25em * sp)
    #align(center)[
      #text(size: 1.95em, weight: "bold", fill: luma(15))[#data.contact.full_name]
      #if data.title != "" {
        v(0.28em * sp)
        text(size: 0.96em, style: "italic", fill: accent)[#data.title]
      }
    ]
    #if chips.len() > 0 {
      v(0.32em * sp)
      render-contact-block(
        chips,
        sep: "  |  ",
        sep-fill: luma(130),
        text-size: 0.87em,
        text-fill: luma(35),
        align-mode: center,
        line-gap: 0.14em * sp,
      )
    }
  ]

  let heading-fn(title) = {
    block(
      sticky: true,
      above: 0.72em * sp,
      below: 0.32em * sp,
      width: 100%,
      inset: (bottom: 2pt),
      stroke: (bottom: 0.65pt + accent),
    )[
      #text(size: 0.95em, weight: "bold", tracking: 0.08em, fill: accent)[#smallcaps(title)]
    ]
  }

  let two-col = style.columns == "2"
  let body = render-sections(
    data,
    accent,
    heading-fn,
    compact: true,
    sp: sp,
    variant: "compact",
    in-columns: two-col,
  )
  if two-col {
    columns(2, gutter: 1.3em)[#body]
  } else {
    body
  }
}
