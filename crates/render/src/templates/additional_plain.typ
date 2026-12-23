// @name: Plain Additional Materials
// @kind: additional
// @api: 1
// @description: Formal plain Typst document for portfolios and additional JD requirements
#import "/lib.typ": *

#let render(data, style, body) = {
  let accent = parse-accent(style.accent)
  let sp = clamp-sp(style.density)
  let paper = resolve-paper(style.paper)
  let font = resolve-font(style.font, ("Libertinus Serif", "New Computer Modern"))
  let base-size = 10pt

  set page(
    paper: paper,
    margin: (
      x: 0.78in,
      top: scale-margin-y(0.72in, sp),
      bottom: scale-margin-y(0.72in, sp),
    ),
    footer: context {
      let total = counter(page).final().first()
      if total > 1 {
        align(center)[
          #text(size: 8.5pt, fill: luma(130))[
            #counter(page).display("1 / 1", both: true)
          ]
        ]
      }
    },
  )

  set text(
    font: font,
    size: base-size,
    fill: luma(30),
  )

  let body-lead = scale-leading(0.62em, sp)
  set par(
    leading: body-lead,
    spacing: body-lead + 0.42em * sp,
    justify: false,
  )

  set list(
    tight: true,
    indent: 0.9em,
    body-indent: 0.4em,
    spacing: body-lead + 0.14em * sp,
    marker: text(fill: accent)[•],
  )

  show link: it => text(fill: accent)[#it]

  show heading.where(level: 1): it => block(above: 1.15em * sp, below: 0.45em * sp, sticky: true)[
    #text(size: 1.18em, weight: "bold", fill: accent)[#it.body]
    #v(0.18em)
    #line(length: 100%, stroke: 0.5pt + luma(215))
  ]

  show heading.where(level: 2): it => block(above: 0.9em * sp, below: 0.35em * sp, sticky: true)[
    #text(size: 1.04em, weight: "bold", fill: luma(25))[#it.body]
  ]

  show heading.where(level: 3): it => block(above: 0.7em * sp, below: 0.25em * sp, sticky: true)[
    #text(size: 0.98em, weight: "semibold", fill: luma(55))[#it.body]
  ]

  // Minimal sender strip
  let has-sender = data.sender.full_name.trim() != ""
  let chips = contact-chips(data.sender, order: "default", underline-links: false, link-fill: accent)
  if has-sender or chips.len() > 0 {
    block(breakable: false, below: 0.9em * sp, width: 100%)[
      #set block(spacing: 0.22em * sp)
      #set par(spacing: 0.22em * sp)
      #if has-sender {
        text(size: 1.05em, weight: "bold", fill: luma(20))[#data.sender.full_name]
      }
      #if chips.len() > 0 {
        if has-sender { v(0.2em * sp) }
        render-contact-block(
          chips,
          sep: "  |  ",
          sep-fill: luma(175),
          text-size: 0.84em,
          text-fill: luma(95),
          align-mode: left,
          line-gap: 0.14em,
        )
      }
      #v(0.45em * sp)
      #line(length: 100%, stroke: 0.5pt + luma(215))
    ]
  }

  // Customizable document heading
  let doc-heading = data.heading.trim()
  if doc-heading != "" {
    block(breakable: false, below: 1.05em * sp, width: 100%)[
      #text(size: 1.55em, weight: "bold", fill: accent)[#doc-heading]
      #v(0.32em * sp)
      #line(length: 100%, stroke: 1.2pt + accent)
    ]
  }

  // Raw Typst body
  body
}
