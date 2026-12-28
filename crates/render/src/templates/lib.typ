// Shared Resume Tailor Typst library (api = 1)
// Imported by built-in and user templates via `#import "/lib.typ": *`

#let parse-accent(hex-str) = {
  if hex-str == none or hex-str == "" {
    rgb("#1e3a5f")
  } else {
    rgb(hex-str)
  }
}

#let resolve-paper(paper) = {
  if paper == "a4" { "a4" } else { "us-letter" }
}

#let resolve-font(font, default-font) = {
  if font != none and font != "" {
    if font == "serif" { ("Libertinus Serif", "New Computer Modern") }
    else if font == "mono" { "DejaVu Sans Mono" }
    else if font == "sans" { ("Atkinson Hyperlegible Next", "Libertinus Serif") }
    else { font }
  } else {
    default-font
  }
}

/// Clamp spacing multiplier (`style.density`) to a safe, readable range.
/// Density scales vertical rhythm (margins, gaps, and subtly line-height)
/// without shrinking typography to unreadable sizes.
#let clamp-sp(density) = {
  if density == none {
    1.0
  } else {
    calc.max(0.55, calc.min(1.5, float(density)))
  }
}

/// Gently scale line leading with `sp` (mirrors Vue's `0.9 + 0.1 * sp`).
#let scale-leading(base, sp) = base * (0.86 + 0.14 * sp)

/// Gently scale vertical page margin with `sp`.
#let scale-margin-y(base, sp) = base * (0.78 + 0.22 * sp)

#let markup(text) = {
  if text == none or text == "" {
    none
  } else {
    eval(text, mode: "markup")
  }
}

/// Strip leading protocol (`https://`, `http://`) and trailing `/` for clean display.
#let display-url(raw) = {
  let s = raw.trim()
  if s.starts-with("https://") { s = s.slice(8) }
  else if s.starts-with("http://") { s = s.slice(7) }
  if s.ends-with("/") { s = s.slice(0, s.len() - 1) }
  s
}

/// Build an `https://` href from a bare domain or URL; returns `none` if not URL-like.
#let link-href(raw) = {
  let s = raw.trim()
  if s == "" { return none }
  if s.starts-with("http://") or s.starts-with("https://") { return s }
  if s.contains(".") and not s.contains(" ") { return "https://" + s }
  none
}

/// Render a URL or `"Label: url"` string as an unbreakable clickable link.
#let format-link(raw, underline-link: false, fill: auto) = {
  let s = raw.trim()
  if s == "" { return none }

  // Handle `"GitHub: github.com/user"` style prefixes cleanly
  let colon-idx = s.position(": ")
  if colon-idx != none and not s.starts-with("http") {
    let prefix = s.slice(0, colon-idx + 2)
    let rest = s.slice(colon-idx + 2).trim()
    let href = link-href(rest)
    if href != none {
      let disp = display-url(rest)
      let styled = if underline-link { underline(offset: 1.5pt, stroke: 0.45pt)[#disp] } else { disp }
      let linked = if fill != auto { text(fill: fill)[#link(href)[#styled]] } else { link(href)[#styled] }
      return box[#prefix#linked]
    }
  }

  let href = link-href(s)
  if href != none {
    let disp = display-url(s)
    let styled = if underline-link { underline(offset: 1.5pt, stroke: 0.45pt)[#disp] } else { disp }
    let linked = if fill != auto { text(fill: fill)[#link(href)[#styled]] } else { link(href)[#styled] }
    box[#linked]
  } else {
    box[#s]
  }
}

/// Render up to 4 optional custom contact fields (`<name>: <value>`).
#let custom-contact-chips(contact, underline-links: false, link-fill: auto) = {
  let raw = contact.at("custom_fields", default: ())
  if raw == none or raw.len() == 0 { return () }
  let capped = raw.slice(0, calc.min(4, raw.len()))
  let items = ()
  for cf in capped {
    let n = cf.at("name", default: "").trim()
    let v = cf.at("value", default: "").trim()
    if v == "" { continue }
    let val-el = format-link(v, underline-link: underline-links, fill: link-fill)
    if n != "" {
      items.push(box[#n: #val-el])
    } else {
      items.push(val-el)
    }
  }
  items
}

#let contact-parts(contact) = {
  let items = ()
  if contact.email != "" { items.push(contact.email) }
  if contact.phone != "" { items.push(contact.phone) }
  if contact.location != "" { items.push(contact.location) }
  if contact.website != "" { items.push(contact.website) }
  if contact.linkedin != "" { items.push(contact.linkedin) }
  let raw = contact.at("custom_fields", default: ())
  if raw != none {
    for cf in raw.slice(0, calc.min(4, raw.len())) {
      let n = cf.at("name", default: "").trim()
      let v = cf.at("value", default: "").trim()
      if v != "" {
        items.push(if n != "" { n + ": " + v } else { v })
      }
    }
  }
  items
}

/// Build an array of unbreakable, clickable contact chips (`box`ed so URLs never split mid-token).
#let contact-chips(contact, order: "default", underline-links: false, link-fill: auto) = {
  let items = ()
  let push-phone = () => {
    if contact.phone.trim() != "" { items.push(box[#contact.phone.trim()]) }
  }
  let push-email = () => {
    let e = contact.email.trim()
    if e != "" {
      let disp = if underline-links { underline(offset: 1.5pt, stroke: 0.45pt)[#e] } else { e }
      let linked = if link-fill != auto { text(fill: link-fill)[#link("mailto:" + e)[#disp]] } else { link("mailto:" + e)[#disp] }
      items.push(box[#linked])
    }
  }
  let push-location = () => {
    if contact.location.trim() != "" { items.push(box[#contact.location.trim()]) }
  }
  let push-website = () => {
    if contact.website.trim() != "" {
      items.push(format-link(contact.website, underline-link: underline-links, fill: link-fill))
    }
  }
  let push-linkedin = () => {
    if contact.linkedin.trim() != "" {
      items.push(format-link(contact.linkedin, underline-link: underline-links, fill: link-fill))
    }
  }

  if order == "compact" {
    // Jake's Resume order: phone | email | linkedin | website | location
    if contact.phone.trim() != "" { items.push(box[#contact.phone.trim()]) }
    if contact.email.trim() != "" {
      let e = contact.email.trim()
      let disp = if underline-links { underline(offset: 1.5pt, stroke: 0.45pt)[#e] } else { e }
      let linked = if link-fill != auto { text(fill: link-fill)[#link("mailto:" + e)[#disp]] } else { link("mailto:" + e)[#disp] }
      items.push(box[#linked])
    }
    if contact.linkedin.trim() != "" {
      items.push(format-link(contact.linkedin, underline-link: underline-links, fill: link-fill))
    }
    if contact.website.trim() != "" {
      items.push(format-link(contact.website, underline-link: underline-links, fill: link-fill))
    }
    if contact.location.trim() != "" { items.push(box[#contact.location.trim()]) }
  } else {
    if contact.email.trim() != "" {
      let e = contact.email.trim()
      let disp = if underline-links { underline(offset: 1.5pt, stroke: 0.45pt)[#e] } else { e }
      let linked = if link-fill != auto { text(fill: link-fill)[#link("mailto:" + e)[#disp]] } else { link("mailto:" + e)[#disp] }
      items.push(box[#linked])
    }
    if contact.phone.trim() != "" { items.push(box[#contact.phone.trim()]) }
    if contact.location.trim() != "" { items.push(box[#contact.location.trim()]) }
    if contact.website.trim() != "" {
      items.push(format-link(contact.website, underline-link: underline-links, fill: link-fill))
    }
    if contact.linkedin.trim() != "" {
      items.push(format-link(contact.linkedin, underline-link: underline-links, fill: link-fill))
    }
  }
  items + custom-contact-chips(contact, underline-links: underline-links, link-fill: link-fill)
}

/// Join boxed contact chips with a clean separator.
/// If `max-per-line` is set or chips are long, wraps cleanly without dangling separators.
#let join-chips(chips, sep: " | ", sep-fill: luma(140)) = {
  let out = ()
  for (i, chip) in chips.enumerate() {
    if i > 0 {
      out.push(text(fill: sep-fill)[#sep])
    }
    out.push(chip)
  }
  out.join()
}

/// Split contact info into two clean lines (primary contact on line 1, web/social links on line 2)
/// so long contact lists never wrap awkwardly with dangling separators.
#let contact-lines(contact, underline-links: false, link-fill: auto) = {
  let primary = ()
  if contact.email.trim() != "" {
    let e = contact.email.trim()
    let disp = if underline-links { underline(offset: 1.5pt, stroke: 0.45pt)[#e] } else { e }
    let linked = if link-fill != auto { text(fill: link-fill)[#link("mailto:" + e)[#disp]] } else { link("mailto:" + e)[#disp] }
    primary.push(box[#linked])
  }
  if contact.phone.trim() != "" { primary.push(box[#contact.phone.trim()]) }
  if contact.location.trim() != "" { primary.push(box[#contact.location.trim()]) }

  let links = ()
  if contact.website.trim() != "" {
    links.push(format-link(contact.website, underline-link: underline-links, fill: link-fill))
  }
  if contact.linkedin.trim() != "" {
    links.push(format-link(contact.linkedin, underline-link: underline-links, fill: link-fill))
  }
  links = links + custom-contact-chips(contact, underline-links: underline-links, link-fill: link-fill)
  (primary: primary, links: links)
}

/// Lay out contact chips into at most 2 balanced lines within the available width.
/// - Fits on 1 line when possible.
/// - Splits into 2 balanced lines otherwise (never leaving a dangling separator).
/// - Gently scales font size down if needed so even 5 standard + 4 custom fields
///   strictly occupy no more than 2 lines.
#let render-contact-block(
  chips,
  sep: "  |  ",
  sep-fill: luma(145),
  text-size: 0.86em,
  text-fill: luma(60),
  align-mode: center,
  line-gap: 0.34em,
) = {
  if chips.len() == 0 { return none }
  layout(avail => {
    set block(spacing: 0pt)
    set par(spacing: line-gap)
    let measure-row(slice, sz) = {
      let row = join-chips(slice, sep: sep, sep-fill: sep-fill)
      measure(text(size: sz, fill: text-fill)[#row]).width
    }

    let one-w = measure-row(chips, text-size)
    if one-w <= avail.width or chips.len() == 1 {
      let ratio = if one-w > avail.width and one-w > 0pt {
        calc.max(0.68, (avail.width / one-w) * 0.99)
      } else {
        1.0
      }
      align(align-mode)[
        #text(size: text-size * ratio, fill: text-fill)[#join-chips(chips, sep: sep, sep-fill: sep-fill)]
      ]
    } else {
      // Pick the split point that balances the two lines (minimizing max line width)
      let best-k = 1
      let best-max = 100000pt
      for k in range(1, chips.len()) {
        let w1 = measure-row(chips.slice(0, k), text-size)
        let w2 = measure-row(chips.slice(k), text-size)
        let m = calc.max(w1, w2)
        if m < best-max {
          best-max = m
          best-k = k
        }
      }

      let ratio = if best-max > avail.width and best-max > 0pt {
        calc.max(0.66, (avail.width / best-max) * 0.985)
      } else {
        1.0
      }
      let eff-size = text-size * ratio
      let row1 = join-chips(chips.slice(0, best-k), sep: sep, sep-fill: sep-fill)
      let row2 = join-chips(chips.slice(best-k), sep: sep, sep-fill: sep-fill)

      align(align-mode)[
        #text(size: eff-size, fill: text-fill)[#row1]
        #v(line-gap, weak: true)
        #text(size: eff-size, fill: text-fill)[#row2]
      ]
    }
  })
}

/// Split a comma-separated string into trimmed non-empty tokens.
#let split-comma(raw) = {
  if raw == none or raw == "" { return () }
  raw.split(",").map(s => s.trim()).filter(s => s != "")
}

#let date-range(start, end, current: false) = {
  let s = if start == none { "" } else { start.trim() }
  let e = if current { "Present" } else if end == none { "" } else { end.trim() }
  if s != "" and e != "" {
    s + " – " + e
  } else if s != "" {
    s
  } else {
    e
  }
}

/// Render rich markup (bullets or details) with tight, consistent spacing even if the
/// source text contains blank lines between list items (loose lists).
#let render-body-markup(
  raw,
  sp: 1.0,
  compact: false,
  marker: auto,
  text-fill: auto,
) = {
  if raw == none or raw.trim() == "" { return none }
  let lead = scale-leading(if compact { 0.46em } else { 0.52em }, sp)
  let bullet-gap = lead + (if compact { 0.12em } else { 0.16em }) * sp
  let para-gap = lead + (if compact { 0.18em } else { 0.24em }) * sp
  let top-gap = (if compact { 0.38em } else { 0.44em }) * sp
  let indent-val = if compact { 0.55em } else { 0.7em }
  let body-indent-val = if compact { 0.35em } else { 0.4em }

  block(above: top-gap, below: 0pt, width: 100%)[
    #set par(
      leading: lead,
      spacing: para-gap,
    )
    #set list(
      tight: true,
      indent: indent-val,
      body-indent: body-indent-val,
      spacing: bullet-gap,
      marker: if marker != auto { marker } else { [•] },
    )
    #set enum(
      tight: true,
      indent: indent-val,
      body-indent: body-indent-val,
      spacing: bullet-gap,
    )
    #if text-fill != auto {
      set text(fill: text-fill)
      markup(raw)
    } else {
      markup(raw)
    }
  ]
}

#let format-degree(degree, field, gpa, sep: " in ", pursuing: false) = {
  let d = if degree == none { "" } else { degree.trim() }
  let fld = if field == none { "" } else { field.trim() }
  let g = if gpa == none { "" } else { gpa.trim() }
  let base = if d != "" and fld != "" {
    d + sep + fld
  } else if d != "" {
    d
  } else {
    fld
  }
  if pursuing and base != "" and not lower(base).starts-with("pursuing") {
    base = "Pursuing " + base
  }
  if g != "" {
    if base != "" { base + ", GPA: " + g } else { "GPA: " + g }
  } else {
    base
  }
}

#let render-entry(
  sec-id,
  item,
  accent,
  compact: false,
  sp: 1.0,
  variant: "default",
  in-row: false,
  narrow: false,
) = {
  let f = item.fields
  let eff-variant = if variant == "default" {
    if compact { "compact" } else { "classic" }
  } else {
    variant
  }
  let is-narrow = in-row or narrow

  let date-fill = if eff-variant == "compact" { luma(45) } else if eff-variant == "minimal" { luma(115) } else { luma(90) }
  let sub-fill = if eff-variant == "compact" { luma(40) } else if eff-variant == "minimal" { accent } else { luma(80) }
  let body-fill = if eff-variant == "modern" or eff-variant == "minimal" { luma(55) } else { auto }
  let bullet-marker = if eff-variant == "minimal" { text(fill: accent)[•] } else { [•] }

  let entry-gap = if sec-id == "skills" {
    if eff-variant == "modern" { 0.34em * sp }
    else if compact { 0.24em * sp }
    else { 0.26em * sp }
  } else if sec-id == "education" {
    (if compact { 0.34em } else { 0.46em }) * sp
  } else {
    (if compact { 0.48em } else { 0.62em }) * sp
  }

  let is-short = sec-id == "skills" or sec-id == "education"

  block(breakable: not is-short, above: 0pt, below: if in-row { 0pt } else { entry-gap }, width: 100%)[
    #if sec-id == "experience" [
      #let dates = date-range(f.start_date, f.end_date, current: f.current == "true")
      #block(sticky: true, above: 0pt, below: 0pt, width: 100%)[
        #set block(spacing: 0.42em * sp)
        #set par(spacing: 0.42em * sp)
        #grid(
          columns: (1fr, auto),
          column-gutter: 0.7em,
          align: (left + top, right + top),
          [#text(weight: "bold", fill: luma(20))[#f.role]],
          [#if dates != "" {
            let date-style = if eff-variant == "classic" { "italic" } else { "normal" }
            box[#text(size: 0.9em, style: date-style, fill: date-fill)[#dates]]
          }],
        )
        #if f.company != "" or f.location != "" [
          #if eff-variant == "compact" and not is-narrow and f.company != "" and f.location != "" [
            #grid(
              columns: (1fr, auto),
              column-gutter: 0.7em,
              align: (left + top, right + top),
              [#text(size: 0.95em, style: "italic", fill: sub-fill)[#f.company]],
              [#box[#text(size: 0.92em, style: "italic", fill: luma(85))[#f.location]]],
            )
          ] else [
            #let sub-parts = ()
            #if f.company != "" { sub-parts.push(f.company) }
            #if f.location != "" { sub-parts.push(f.location) }
            #text(
              size: 0.94em,
              style: if eff-variant == "modern" or eff-variant == "minimal" { "normal" } else { "italic" },
              fill: sub-fill,
            )[#sub-parts.join("  ·  ")]
          ]
        ]
      ]
      #render-body-markup(f.bullets, sp: sp, compact: compact, marker: bullet-marker, text-fill: body-fill)
    ] else if sec-id == "projects" [
      #let dates = date-range(f.start_date, f.end_date)
      #let has-link = f.link != ""
      #let has-tech = f.tech != ""
      #let link-len = if has-link { display-url(f.link).len() + 3 } else { 0 }
      // In compact single-column mode, only inline tech+link on line 1 when the full line fits cleanly
      #let inline-meta = eff-variant == "compact" and not is-narrow and (f.name.len() + f.tech.len() + link-len < 72)
      #block(sticky: true, above: 0pt, below: 0pt, width: 100%)[
        #set block(spacing: 0.42em * sp)
        #set par(spacing: 0.42em * sp)
        #grid(
          columns: (1fr, auto),
          column-gutter: 0.7em,
          align: (left + top, right + top),
          [
            #text(weight: "bold", fill: luma(20))[#f.name]
            #if inline-meta [
              #if has-tech [#text(fill: luma(140))[ | ]#text(size: 0.93em, style: "italic", fill: luma(60))[#f.tech]]
              #if has-link [#text(fill: luma(140))[ | ]#text(size: 0.9em, fill: accent)[#format-link(f.link, underline-link: true)]]
            ]
          ],
          [#if dates != "" {
            let date-style = if eff-variant == "classic" { "italic" } else { "normal" }
            box[#text(size: 0.9em, style: date-style, fill: date-fill)[#dates]]
          }],
        )
        #if not inline-meta and (has-tech or has-link) [
          #let meta-bits = ()
          #if has-tech { meta-bits.push([#f.tech]) }
          #if has-link {
            meta-bits.push(format-link(f.link, underline-link: eff-variant == "compact", fill: accent))
          }
          #text(
            size: 0.93em,
            style: if eff-variant == "modern" or eff-variant == "minimal" { "normal" } else { "italic" },
            fill: sub-fill,
          )[#meta-bits.join([  ·  ])]
        ]
      ]
      #render-body-markup(f.bullets, sp: sp, compact: compact, marker: bullet-marker, text-fill: body-fill)
    ] else if sec-id == "education" [
      #let dates = date-range(f.start_date, f.end_date)
      #let is-pursuing = f.at("pursuing", default: "false") == "true"
      #let deg-line = format-degree(
        f.degree,
        f.field,
        f.gpa,
        sep: if eff-variant == "minimal" { " · " } else { " in " },
        pursuing: is-pursuing,
      )
      #block(sticky: true, above: 0pt, below: 0pt, width: 100%)[
        #set block(spacing: 0.42em * sp)
        #set par(spacing: 0.42em * sp)
        #grid(
          columns: (1fr, auto),
          column-gutter: 0.6em,
          align: (left + top, right + top),
          [#text(weight: "bold", fill: luma(20))[#f.school]],
          [#if dates != "" {
            let date-style = if eff-variant == "classic" { "italic" } else { "normal" }
            box[#text(size: 0.9em, style: date-style, fill: date-fill)[#dates]]
          }],
        )
        #if deg-line != "" [
          #text(
            size: 0.94em,
            style: if eff-variant == "modern" or eff-variant == "minimal" { "normal" } else { "italic" },
            fill: if eff-variant == "minimal" { luma(75) } else { sub-fill },
          )[#deg-line]
        ]
      ]
      #if f.details != "" [
        #render-body-markup(
          f.details,
          sp: sp,
          compact: compact,
          marker: bullet-marker,
          text-fill: if eff-variant == "minimal" or eff-variant == "modern" { luma(85) } else { luma(55) },
        )
      ]
    ] else if sec-id == "skills" [
      #set par(spacing: 0.2em * sp)
      #if eff-variant == "modern" [
        #let tokens = split-comma(f.items)
        #text(size: 0.92em, weight: "bold", fill: luma(25))[#f.category]
        #if tokens.len() > 0 [
          #h(0.4em)
          #for tok in tokens [
            #box(
              fill: accent.lighten(88%),
              stroke: 0.4pt + accent.lighten(60%),
              radius: 2.5pt,
              inset: (x: 4pt, y: 1.5pt),
              baseline: 15%,
            )[#text(size: 0.85em, weight: "medium", fill: accent.darken(15%))[#markup(tok)]]
            #h(2.5pt)
          ]
        ] else [
          #h(0.3em)#markup(f.items)
        ]
      ] else if eff-variant == "minimal" [
        #let tokens = split-comma(f.items)
        #text(weight: "semibold", fill: luma(25))[#f.category:]
        #h(0.35em)
        #text(fill: luma(65))[#markup(f.items)]
      ] else [
        #text(weight: "bold", fill: luma(20))[#f.category:] #markup(f.items)
      ]
    ] else [
      #block(sticky: true, above: 0pt, below: 0pt, width: 100%)[
        #set block(spacing: 0.42em * sp)
        #set par(spacing: 0.42em * sp)
        #grid(
          columns: (1fr, auto),
          column-gutter: 0.7em,
          align: (left + top, right + top),
          [#text(weight: "bold", fill: luma(20))[#f.heading]],
          [#if f.dates != "" {
            let date-style = if eff-variant == "classic" { "italic" } else { "normal" }
            box[#text(size: 0.9em, style: date-style, fill: date-fill)[#f.dates]]
          }],
        )
        #if f.sub != "" [
          #text(
            size: 0.94em,
            style: if eff-variant == "modern" or eff-variant == "minimal" { "normal" } else { "italic" },
            fill: sub-fill,
          )[#f.sub]
        ]
      ]
      #render-body-markup(f.body, sp: sp, compact: compact, marker: bullet-marker, text-fill: body-fill)
    ]
  ]
}

#let render-sections(
  data,
  accent,
  heading-fn,
  compact: false,
  sp: 1.0,
  variant: "default",
  in-columns: false,
) = {
  let first-section = true
  for sec in data.sections {
    if not sec.visible { continue }

    if sec.id == "summary" {
      if data.summary != "" {
        heading-fn(sec.title)
        block(breakable: false, above: 0pt, below: (if compact { 0.35em } else { 0.55em }) * sp, width: 100%)[
          #set text(fill: if variant == "modern" or variant == "minimal" { luma(55) } else { luma(30) })
          #markup(data.summary)
        ]
        first-section = false
      }
      continue
    }

    let visible-items = sec.items.filter(it => it.visible)
    if visible-items.len() == 0 { continue }

    heading-fn(sec.title)
    first-section = false

    // Collapse per-section 2-col row grids when already inside a 2-column page layout
    let use-row = sec.direction == "row" and visible-items.len() > 1 and not in-columns

    if use-row {
      let row-gap = if sec.id == "skills" {
        (if compact { 0.22em } else { 0.34em }) * sp
      } else {
        (if compact { 0.36em } else { 0.55em }) * sp
      }
      block(above: 0pt, below: (if compact { 0.32em } else { 0.5em }) * sp, width: 100%)[
        #set block(spacing: 0pt)
        #grid(
          columns: (1fr, 1fr),
          column-gutter: if compact { 1.1em } else { 1.4em },
          row-gutter: row-gap,
          ..visible-items.map(it => render-entry(
            sec.id,
            it,
            accent,
            compact: compact,
            sp: sp,
            variant: variant,
            in-row: true,
          )),
        )
      ]
    } else {
      for it in visible-items {
        render-entry(
          sec.id,
          it,
          accent,
          compact: compact,
          sp: sp,
          variant: variant,
          in-row: false,
          narrow: in-columns,
        )
      }
    }
  }
}

#let letter-shell(
  data,
  style,
  default-font: ("Libertinus Serif", "New Computer Modern"),
  header-align: left,
  variant: "classic",
) = {
  let accent = parse-accent(style.accent)
  let sp = clamp-sp(style.density)
  let base-size = 10.5pt

  set page(
    paper: resolve-paper(style.paper),
    margin: (
      x: 0.85in,
      y: scale-margin-y(0.75in, sp),
    ),
  )
  set text(
    font: resolve-font(style.font, default-font),
    size: base-size,
    fill: luma(35),
  )
  let letter-lead = scale-leading(0.6em, sp)
  set par(
    leading: letter-lead,
    spacing: letter-lead + 0.45em * sp,
    justify: false,
  )
  set list(
    tight: true,
    indent: 0.8em,
    body-indent: 0.4em,
    spacing: letter-lead + 0.16em * sp,
    marker: if variant == "minimal" { text(fill: accent)[•] } else { [•] },
  )

  let letter-chips = contact-chips(data.sender, order: "default", underline-links: false)

  // Sender header (strictly <= 2 balanced contact lines)
  if variant == "minimal" {
    block(breakable: false, below: 0.8em * sp, width: 100%)[
      #set block(spacing: 0.25em * sp)
      #set par(spacing: 0.25em * sp)
      #text(size: 1.05em, weight: "bold", tracking: 0.2em, fill: accent)[#upper(data.sender.full_name)]
      #if letter-chips.len() > 0 {
        v(0.34em * sp)
        render-contact-block(
          letter-chips,
          sep: "  ·  ",
          sep-fill: luma(175),
          text-size: 0.84em,
          text-fill: luma(100),
          align-mode: left,
          line-gap: 0.14em,
        )
      }
      #v(0.55em * sp)
      #line(length: 100%, stroke: 0.5pt + luma(210))
    ]
  } else if variant == "modern" {
    block(breakable: false, below: 0.9em * sp, width: 100%)[
      #set block(spacing: 0.25em * sp)
      #set par(spacing: 0.25em * sp)
      #text(size: 1.85em, weight: "bold", fill: accent)[#data.sender.full_name]
      #if letter-chips.len() > 0 {
        v(0.34em * sp)
        render-contact-block(
          letter-chips,
          sep: "  ·  ",
          sep-fill: luma(165),
          text-size: 0.85em,
          text-fill: luma(95),
          align-mode: left,
          line-gap: 0.12em,
        )
      }
      #v(0.55em * sp)
      #line(length: 100%, stroke: 1.6pt + accent)
    ]
  } else {
    // Classic
    block(breakable: false, below: 0.9em * sp, width: 100%)[
      #set block(spacing: 0.25em * sp)
      #set par(spacing: 0.25em * sp)
      #align(header-align)[
        #text(size: 1.9em, weight: "bold", fill: luma(20))[#data.sender.full_name]
      ]
      #if letter-chips.len() > 0 {
        v(0.34em * sp)
        render-contact-block(
          letter-chips,
          sep: "  |  ",
          sep-fill: luma(165),
          text-size: 0.85em,
          text-fill: luma(95),
          align-mode: header-align,
          line-gap: 0.12em,
        )
      }
      #v(0.55em * sp)
      #line(length: 100%, stroke: 0.8pt + accent)
    ]
  }

  // Date
  if data.date_display != "" {
    block(breakable: false, below: 0.9em * sp)[
      #text(size: 0.95em, fill: if variant == "minimal" { luma(110) } else { luma(80) })[#data.date_display]
    ]
  }

  // Recipient block (avoid duplicating company name if recipient address already contains it)
  let has-recipient = data.posting.recipient != none
  let rec-name = if has-recipient { data.posting.recipient.name_or_title.trim() } else { "" }
  let rec-addr = if has-recipient { data.posting.recipient.address.trim() } else { "" }
  let company = data.posting.company.trim()
  let addr-lines = if rec-addr != "" {
    rec-addr.split("\n").map(s => s.trim()).filter(s => s != "")
  } else {
    ()
  }
  let norm-name(s) = lower(s.trim().trim(".", at: end).trim(",", at: end))
  let show-company = company != "" and not addr-lines.any(l => {
    let ll = norm-name(l)
    let cl = norm-name(company)
    ll != "" and (ll.contains(cl) or cl.contains(ll))
  })

  if rec-name != "" or addr-lines.len() > 0 or show-company {
    block(breakable: false, below: 0.95em * sp)[
      #set par(leading: 0.45em, spacing: 0.2em)
      #if rec-name != "" [
        #text(weight: if variant == "minimal" { "semibold" } else { "bold" }, fill: luma(20))[#rec-name] \
      ]
      #if show-company [
        #text(fill: if variant == "minimal" { luma(100) } else { luma(65) })[#company] \
      ]
      #for (i, line-str) in addr-lines.enumerate() [
        #text(fill: if variant == "minimal" { luma(100) } else { luma(65) })[#line-str]
        #if i + 1 < addr-lines.len() [ \ ]
      ]
    ]
  }

  // Subject / Re: line (respects data.show_re_line)
  if data.show_re_line and data.re_line != "" {
    block(breakable: false, below: 0.95em * sp, width: 100%)[
      #if variant == "minimal" {
        text(size: 0.9em, weight: "semibold", tracking: 0.1em, fill: accent)[#upper(data.re_line)]
      } else if variant == "classic" {
        align(center)[#text(weight: "bold", fill: luma(20))[#data.re_line]]
      } else {
        text(weight: "bold", fill: luma(20))[#data.re_line]
      }
    ]
  }

  // Body
  block(above: 0pt, below: 0pt, width: 100%)[
    #markup(data.body)
  ]

  // Signature block (includes credential_line underneath sender's name)
  if variant == "minimal" {
    v(1.1em * sp)
    line(length: 100%, stroke: 0.5pt + luma(215))
    v(0.65em * sp)
  } else {
    v(1.15em * sp)
  }

  block(breakable: false)[
    #set par(leading: 0.45em, spacing: 0.2em)
    #let signoff = if data.signoff.trim() != "" { data.signoff.trim() } else { "Sincerely," }
    #signoff
    #v(1.2em * sp)
    #text(weight: if variant == "minimal" { "semibold" } else { "bold" }, fill: luma(20))[#data.sender.full_name]
    #if data.credential_line.trim() != "" [
      \ #text(size: 0.92em, fill: luma(95))[#data.credential_line.trim()]
    ]
  ]
}
