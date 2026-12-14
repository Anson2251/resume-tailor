// @name: Modern Letter
// @kind: letter
// @api: 1
// @description: Left-aligned accent-name business cover letter
#import "/lib.typ": *

#let render(data, style) = letter-shell(
  data,
  style,
  default-font: ("Source Sans 3", "Libertinus Sans"),
  header-align: left,
  variant: "modern",
)
