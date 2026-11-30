# Store themes are store attributes, not visitor preferences

the source app's storefront theme is chosen by the store owner, while spider7's own UI
theme is a visitor-local choice. MyShop keeps both at their proper levels: a store's
theme is pinned by its owner through the office theme picker into
`theme_settings.theme_key`, and the storefront renders that palette with no visitor
override (a visitor cannot re-theme a store). The office surface itself offers light
+ dark as a visitor-local localStorage choice, spider7-style. All palettes — the five
ported upstream Standard keys, the `default` house palette, and the office `dark`
set — live as `html[data-theme]` token blocks in one hand-written `myshop.css` on
spider7's 35-token contract.

**Considered options**: visitor-selectable storefront theme (the spider7 behavior —
rejected: it breaks "the store looks the way its owner set it" and would couple the
storefront shell to a store×theme UI contract); per-theme template sets (rejected:
heavier than the PoC needs, and the token mechanism already carries each theme's
identity).

**Consequences**: the storefront shell carries no theme select, the office shell
does; `default` doubles as the office's light theme; picking a theme in the office
is a data write that the storefront reads on its next render.
