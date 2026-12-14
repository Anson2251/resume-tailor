// @name: Minimal
// @kind: resume
// @api: 1
// @description: Airy, understated typography with accent highlights and hairlines
#import "/lib.typ": *

#let render(data, style) = {
  let accent = parse-accent(style.accent)
  let sp = clamp-sp(style.density)
  let base-size = 9.3pt

  set page(
    paper: resolve-paper(style.paper),
    margin: (
      x: 0.54in,
      y: scale-margin-y(0.44in, sp),
    ),
  )
  set text(
    font: resolve-font(style.font, ("Atkinson Hyperlegible Next", "Libertinus Sans")),
    size: base-size,
    fill: luma(40),
  )
  let lead = scale-leading(0.52em, sp)
  set par(
    leading: lead,
    spacing: lead + 0.4em * sp,
  )

  let all-chips = ()
  if data.contact.email.trim() != "" {
    let e = data.contact.email.trim()
    all-chips.push(box[#link("mailto:" + e)[#e]])
  }
  if data.contact.phone.trim() != "" { all-chips.push(box[#data.contact.phone.trim()]) }
  if data.contact.location.trim() != "" { all-chips.push(box[#data.contact.location.trim()]) }
  if data.contact.website.trim() != "" {
    all-chips.push(format-link(data.contact.website, underline-link: false, fill: accent))
  }
  if data.contact.linkedin.trim() != "" {
    all-chips.push(format-link(data.contact.linkedin, underline-link: false, fill: accent))
  }
  all-chips = all-chips + custom-contact-chips(data.contact, underline-links: false, link-fill: accent)

  block(
    breakable: false,
    above: 0pt,
    below: 0.65em * sp,
    width: 100%,
    inset: (bottom: 0.55em * sp),
    stroke: (bottom: 0.5pt + luma(215)),
  )[
    #set block(spacing: 0.28em * sp)
    #set par(spacing: 0.28em * sp)
    #text(size: 2.15em, weight: "regular", tracking: -0.01em, fill: luma(18))[#data.contact.full_name]
    #if data.title != "" {
      v(0.3em * sp)
      text(size: 1.02em, weight: "semibold", fill: accent)[#data.title]
    }
    #if all-chips.len() > 0 {
      v(0.50em * sp)
      render-contact-block(
        all-chips,
        sep: "  ·  ",
        sep-fill: luma(175),
        text-size: 0.87em,
        text-fill: luma(95),
        align-mode: left,
        line-gap: 0.36em * sp,
      )
    }
  ]

  let heading-fn(title) = {
    block(
      sticky: true,
      above: 0.82em * sp,
      below: 0.36em * sp,
      width: 100%,
    )[
      #text(size: 0.84em, weight: "semibold", tracking: 0.18em, fill: luma(125))[#upper(title)]
    ]
  }

  let two-col = style.columns == "2"
  let body = render-sections(
    data,
    accent,
    heading-fn,
    compact: false,
    sp: sp,
    variant: "minimal",
    in-columns: two-col,
  )
  if two-col {
    columns(2, gutter: 1.55em)[#body]
  } else {
    body
  }
}
