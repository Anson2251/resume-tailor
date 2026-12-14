// @name: Classic Letter
// @kind: letter
// @api: 1
// @description: Traditional centered-header cover letter with centered Re: line
#import "/lib.typ": *

#let render(data, style) = letter-shell(
  data,
  style,
  default-font: ("Libertinus Serif", "New Computer Modern"),
  header-align: center,
  variant: "classic",
)
