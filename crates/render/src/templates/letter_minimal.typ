// @name: Minimal Letter
// @kind: letter
// @api: 1
// @description: Understated small-caps header cover letter with hairlines
#import "/lib.typ": *

#let render(data, style) = letter-shell(
  data,
  style,
  default-font: ("Atkinson Hyperlegible Next", "Libertinus Sans"),
  header-align: left,
  variant: "minimal",
)
