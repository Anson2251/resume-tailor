// @name: Modern Letter
// @kind: letter
// @api: 1
// @description: Left-aligned accent-name business cover letter
#import "/lib.typ": *

#let render(data, style) = letter-shell(
  data,
  style,
  default-font: ("Liberation Sans", "Inter", "Libertinus Serif"),
  header-align: left,
  variant: "modern",
)
