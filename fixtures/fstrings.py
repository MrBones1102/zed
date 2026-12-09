"""Highlighting fixture for f-strings. Compare against VS Code (Default Dark+)."""

name = "world"
width = 12
items = {"key": [1, 2, 3]}


class Point:
    x = 1.5
    y = -2.0


p = Point()

# Plain strings: must look exactly like before the change.
plain = "hello {name}"
raw = r"C:\path\{name}"
byte_string = b"bytes {name}"
escaped = "tab\tnewline\n"

# Basic interpolation.
basic = f"hello {name}"
upper_prefix = F"hello {name}"

# Conversion and format spec, including a nested replacement field.
conversion = f"{name!r}"
spec = f"{width:>10}"
nested_spec = f"{name!r:>{width}}"
numeric = f"{p.x:.3f} {p.y:+.2e} {width:#06x} {width:,}"

# Expressions: attribute access, subscripts, calls, arithmetic, conditionals.
attribute = f"{p.x}, {p.y}"
subscript = f"{items['key'][0]} and {items["key"][-1]}"
call = f"{len(items)} {name.upper()} {', '.join(str(i) for i in items['key'])}"
arithmetic = f"{width * 2 + 1}"
conditional = f"{'wide' if width > 10 else 'narrow'}"

# Self-documenting expressions (3.8+).
debug = f"{width=} {name = !r} {p.x=:.1f}"

# Escaped braces: literal text, not interpolations.
literal_braces = f"{{not interpolated}} but {name} is"

# Prefix combinations.
raw_f = rf"C:\{name}\path\d+"
raw_f_upper = Rf"{name}\n stays raw"
f_raw = fr"{name}\t"
bytes_note = "f-strings cannot be bytes; br'' stays a plain string"

# Triple-quoted and multi-line.
triple = f"""
Name:  {name}
Width: {width:>5}
Items: {items!s}
"""
triple_single = f'''{name}
{width}'''

# Escape sequences inside f-strings.
escapes = f"{name}\t{width}\n"

# Nested f-strings (3.12+ allows reusing the same quote).
nested = f"{f'{name}'}"
nested_same_quote = f"{f"{name}"}"

# Implicit concatenation mixing f-strings and plain strings.
concatenated = (
    f"{name} "
    "plain {name} "
    f"{width}"
)

# Lambda and walrus inside (must be parenthesized).
lambda_expr = f"{(lambda x: x * 2)(width)}"
walrus = f"{(n := width)}"

# Docstring-position f-string is NOT a docstring; should stay f-string colored.
def function():
    f"{name} is not a docstring"
    return f"{name}"
