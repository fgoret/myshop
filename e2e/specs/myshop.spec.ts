import { expect, test, type Page } from "@playwright/test";

// MyShop-port ticket 15 — the Playwright e2e suite (spec §8, spec §1's
// success criteria): the browser-level acts against the *installed*
// binary on the real local Apache, the complement to the spawn wire
// tests in `crates/app/tests/cgi_harness.rs`, which pin the CGI bytes
// but cannot see what htmx does with them.
//
// Host pin: `http://myshop` (spec §4.3's single site; the user-managed
// vhost: `ServerName myshop` → 127.0.0.1, DocumentRoot /opt/www/myshop,
// `+ExecCGI`). **URL form: the bare vhost path** — every act addresses
// `http://myshop/?m=…`; the vhost's `DirectoryIndex myshop.cgi` serves
// the installed binary at that path (the explicit
// `http://myshop/myshop.cgi?m=…` form is equivalent — the in-page
// relative `?m=…` hrefs resolve against whichever document URL the act
// stands on). The vhost's `Alias /myshop /opt/www/myshop` resolves the
// in-head `/myshop/static/…` asset refs to the installed static tree.
//
// Data: the production `myshop` schema seeded with the MockMyshop census
// — `MYSHOP_SEED_PROD=1 cargo test -p mock --test seed_production`
// (crates/mock/tests/seed_production.rs — the opt-in gate, so a plain
// `cargo test --workspace` never opens the production schema). The
// census: 5 stores (slug = theme key; the first seeded, `altura`, is the
// default store, THB), 120 products (product 1 is the "Table Lamp" at
// ฿150.00), 5 orders; media row 1 is the 142 813-byte 640×480 PNG the
// deploy-smoke check 3 pinned.
//
// The acts keep the schema census-shaped at the end: act 2 restores
// kinema's theme pin and deletes the product it creates; act 3 restores
// the office light preference; act 4 ends in `en`. Act 1's order (and
// any session file in the shared sessions dir) is the intended demo
// activity.
//
// Runs against the *installed* binary: deploy with `./deploy-myshop
// --smoke` first (after any app-source change).
//
// Run story: seed (above), deploy, then `cd e2e && npx playwright test`
// — one-off local; not part of the `cargo` gate.

const BASE = "http://myshop"; // bare fetch cannot use the Playwright project baseURL

// --- Scaffold guard: reachability probe -----------------------------------
// Apache is external infrastructure (no webServer directive). Probe the
// default store's home; on any failure, skip the whole suite with a
// one-line reason instead of failing it — the Rust live-DB
// graceful-skip convention. The probe distinguishes the two failure
// modes: Apache down (the safety net, not the expected path) and the
// app up but the production census not seeded (the act-1
// `data-theme="altura"` pin missing — the seed's command in the reason).
test.beforeAll(async () => {
  let reachable = false;
  let reason = "unreachable";
  try {
    const res = await fetch(BASE + "/?m=shop&c=home");
    if (res.status === 200) {
      const body = await res.text();
      if (body.includes('data-theme="altura"')) reachable = true;
      else
        reason =
          "app up but the census is not seeded on the production `myshop` " +
          "schema (data-theme=\"altura\" missing — run MYSHOP_SEED_PROD=1 " +
          "cargo test -p mock --test seed_production)";
    } else reason = `HTTP ${res.status}`;
  } catch (err) {
    reason = err instanceof Error ? err.message : String(err);
  }
  test.skip(!reachable, `e2e skipped: ${reason}`);
});

// Wait for an ADR-0008 write (htmx POST → 200 + HX-Redirect). The
// redirect target shares the current URL's `c=` field, so a plain URL
// assertion cannot distinguish "the write landed" from "nothing
// happened yet" — the response is the persistence point (the upsert /
// insert runs server-side before the response is written).
const hxPost = (page: Page, marker: string) =>
  page.waitForResponse(
    (r) => r.request().method() === "POST" && r.url().includes(marker),
  );

// --- Act 1: the storefront happy path -------------------------------------
// themed home (the store's pinned `data-theme`) → add to cart (the
// classic CTA, then the stepper's in-place htmx swap) → checkout (name +
// email, the htmx HX-Redirect navigation) → the order page's
// payment-pending banner + the right totals.
test("act 1 — storefront: themed home, add to cart, in-place qty swap, checkout, order with payment pending", async ({
  page,
  context,
}) => {
  // The default store's home (absent `s=` → `altura`): the pinned theme
  // is server-rendered; the banner carries the store name + the tagline
  // (myshop-ui 03 — the display line is the tagline, not the currency
  // code; the currency still drives the card prices below); the featured
  // grid is the first-8 boundary.
  await page.goto("/?m=shop&c=home");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "altura");
  await expect(page.locator(".shop-banner h1")).toHaveText("Altura Home Goods");
  await expect(page.locator(".shop-tagline")).toHaveText(
    "Everyday essentials for a well-kept home.",
  );

  // The storefront's rightmost header control (myshop-ui 03): the
  // "View Cart (N)" chip — after the language switcher, linking to the
  // store-scoped cart. The fresh context's bag is empty → (0).
  const cartChip = page.locator(".site-header .cart-chip");
  await expect(cartChip).toContainText("View Cart (0)");
  await expect(cartChip).toHaveAttribute("href", "?m=shop&c=cart&s=altura");
  // Clicking it lands on the (empty) cart; back to the home to continue.
  await cartChip.click();
  await expect(page).toHaveURL(/c=cart/);
  await expect(page.locator("#cart-region .shop-empty")).toContainText(
    "Your cart is empty",
  );
  await page.goto("/?m=shop&c=home");

  const cards = page.locator(".shop-home .cards .module-card");
  expect(await cards.count()).toBe(8);
  await expect(cards.first()).toContainText("Table Lamp");
  await expect(cards.first()).toContainText("฿150.00");

  // The two-tab bar (ticket myshop-ui 01): "Featured" (the active
  // default) | "All products". "All products" is a full-page request to
  // c=home&tab=all (the retired c=products surface now lives there) — the
  // store's one-shot products table; no htmx / client JS. Switch to it and
  // back (the card grid stands again on Featured).
  await expect(page.locator(".shop-tabs .shop-tab").first()).toHaveClass(
    /shop-tab-active/,
  );
  await page.locator(".shop-tabs .shop-tab", { hasText: "All products" }).click();
  await expect(page).toHaveURL(/c=home&tab=all/);
  await expect(
    page.locator(".myshop-table .myshop-row").first(),
  ).toBeVisible();
  await page
    .locator(".shop-tabs .shop-tab", { hasText: "Featured" })
    .click();
  await expect(
    page.locator(".shop-home .cards .module-card").first(),
  ).toBeVisible();

  // Product 1 (the census's first altura product) → add to cart: the
  // CTA is the classic wire (the GET do_add → the 302 back to the cart
  // page; the link carries no htmx attribute).
  await cards.first().click();
  await expect(page).toHaveURL(/c=product&id=1/);
  await expect(page.locator(".shop-product-detail h1")).toHaveText("Table Lamp");
  await expect(page.locator(".shop-product-price")).toHaveText("฿150.00");
  await page.getByRole("link", { name: "Add to cart" }).click();
  await expect(page).toHaveURL(/c=cart/);
  // The header's View Cart chip is per-request (myshop-ui 03): this
  // full-page cart load shows the seeded line's quantity (1).
  await expect(page.locator(".site-header .cart-chip")).toContainText(
    "View Cart (1)",
  );
  // The line: image (the c=media URL), name, the unit price, the total.
  await expect(page.locator("#cart-region .cart-line")).toContainText("Table Lamp");
  await expect(page.locator("#cart-region .cart-line img")).toHaveAttribute(
    "src",
    "?m=shop&c=media&id=1",
  );
  await expect(
    page.locator("#cart-region .cart-line td.num").first(),
  ).toHaveText("฿150.00");
  await expect(page.locator("#cart-region .qty-value")).toHaveText("1");
  await expect(page.locator("#cart-region .cart-total")).toHaveText("฿150.00");

  // The cart is the session bag: the mshop cookie exists and is HttpOnly.
  const mshop = (await context.cookies()).find((c) => c.name === "mshop");
  expect(mshop, "mshop session cookie after add-to-cart").toBeDefined();
  expect(mshop?.httpOnly).toBe(true);

  // The stepper's "+" is the ADR-0008 htmx wire: the #cart-region
  // fragment swaps in place — no navigation, the URL stands, and the
  // document did not nest (one of each structural element through the
  // swap — the nested-document anomaly the bare-302 htmx arm produced).
  const before = page.url();
  await page.locator("button.qty-btn[aria-label='Increase quantity']").click();
  await expect(page.locator("#cart-region .qty-value")).toHaveText("2");
  await expect(
    page.locator("#cart-region .cart-line td.num").last(),
  ).toHaveText("฿300.00");
  await expect(page.locator("#cart-region .cart-total")).toHaveText("฿300.00");
  expect(page.url(), "the in-place swap did not navigate").toBe(before);
  expect(await page.locator("#cart-region").count()).toBe(1);
  expect(await page.locator(".cart-table").count()).toBe(1);
  expect(await page.locator(".site-header").count()).toBe(1);
  expect(await page.locator("main").count()).toBe(1);

  // Checkout: name + email, then Place order. The placement success
  // rides the htmx wire's HX-Redirect (the ticket-15 app fix — over the
  // `HX-Request` marker a bare 302 would be followed by htmx and swap
  // the order document into #checkout-region instead of navigating).
  await page.locator("#cart-region a.btn-primary[href*='c=checkout']").click();
  await expect(page).toHaveURL(/c=checkout/);
  await page.fill("#checkout-name", "E2e Buyer");
  await page.fill("#checkout-email", "e2e.buyer@example.com");
  await page.getByRole("button", { name: "Place order" }).click();
  await expect(page).toHaveURL(/c=order&num=ST-[0-9A-F]{12}/);

  // The fresh order is pending / unpaid: the banner + the Status row,
  // the customer capture, the itemized line at the cart's total, and
  // the page stands in the order's own store's theme (altura).
  const orderNum = page.url().match(/num=(ST-[0-9A-F]{12})/)?.[1] ?? "";
  await expect(page.locator(".shop-order-detail h1")).toHaveText(
    `Order ${orderNum}`,
  );
  await expect(page.locator(".shop-order-banner")).toBeVisible();
  await expect(page.locator(".shop-order-banner")).toContainText(
    "Payment pending",
  );
  await expect(page.locator(".shop-order-meta")).toContainText("Payment pending");
  await expect(page.locator(".shop-order-detail")).toContainText("E2e Buyer");
  await expect(page.locator(".shop-order-detail")).toContainText(
    "e2e.buyer@example.com",
  );
  const line = page.locator(".shop-order-detail tr.cart-line", {
    hasText: "Table Lamp",
  });
  await expect(line).toBeVisible();
  await expect(line.locator("td").nth(1)).toHaveText("2");
  await expect(line.locator("td").nth(2)).toHaveText("฿300.00");
  await expect(page.locator(".shop-order-detail .cart-total")).toHaveText(
    "฿300.00",
  );
  await expect(page.locator("html")).toHaveAttribute("data-theme", "altura");
});

// --- Act 2: the office acts ------------------------------------------------
// pick a different store theme → the storefront re-renders in that
// theme (and back — the census pin is restored); create a product → it
// appears in the office list + the storefront's "All products" tab
// (`c=home&tab=all`, the retired `c=products` surface) (then delete it:
// the schema stays census-shaped).
test("act 2 — office: the theme pick re-renders the storefront; the created product appears in the shop", async ({
  page,
}) => {
  const STORE = "kinema"; // act 1 keeps the default store; the office acts diversify
  const THEME_OTHER = "pepita";
  const NEW_NAME = "E2E Playwright Product";

  // The current pick is marked server-side (the census pin: kinema).
  await page.goto(`/?m=office&c=themes&s=${STORE}`);
  await expect(page.locator(`.theme-swatch[data-theme="${STORE}"]`)).toHaveClass(
    /is-active/,
  );
  // Pick a different theme: click the swatch tile (the label — the
  // radio is visually hidden at 1px inside the tile, so a direct click
  // on the input is pointer-intercepted; the label click is the user
  // path). Then the form submit — the ADR-0008 wire: the htmx
  // HX-Redirect navigation returns to the themes page, the flash on
  // the hook.
  await page
    .locator(`label.theme-swatch[data-theme="${THEME_OTHER}"] .swatch-card`)
    .click();
  await expect(
    page.locator(`input[name="theme"][value="${THEME_OTHER}"]`),
  ).toBeChecked();
  const pickP = hxPost(page, "a=do_select");
  await page.getByRole("button", { name: "Save theme" }).click();
  await pickP;
  await expect(page).toHaveURL(/c=themes/);
  await expect(page.locator(".theme-swatch.is-active")).toHaveAttribute(
    "data-theme",
    THEME_OTHER,
  );
  // Cross-surface: the storefront re-renders in the picked theme on its
  // next load (the theme_settings lookup is fresh per request).
  await page.goto(`/?m=shop&c=home&s=${STORE}`);
  await expect(page.locator("html")).toHaveAttribute("data-theme", THEME_OTHER);
  // Restore the census pin (the same wire, back the other way).
  await page.goto(`/?m=office&c=themes&s=${STORE}`);
  await page
    .locator(`label.theme-swatch[data-theme="${STORE}"] .swatch-card`)
    .click();
  const restoreP = hxPost(page, "a=do_select");
  await page.getByRole("button", { name: "Save theme" }).click();
  await restoreP;
  await expect(page).toHaveURL(/c=themes/);
  await expect(page.locator(".theme-swatch.is-active")).toHaveAttribute(
    "data-theme",
    STORE,
  );
  await page.goto(`/?m=shop&c=home&s=${STORE}`);
  await expect(page.locator("html")).toHaveAttribute("data-theme", STORE);

  // Create a product: the list's sticky "Add product" footer → the form.
  await page.goto(`/?m=office&c=products&s=${STORE}`);
  await page.locator("a.myshop-add-btn").click();
  await expect(page).toHaveURL(/a=do_new/);
  await expect(page.locator("#product-region h2")).toHaveText("New product");
  await page.fill("#office-product-name", NEW_NAME);
  await page.fill("#office-product-description", "Created by the e2e suite.");
  await page.fill("#office-product-price", "19.99");
  await page.locator("#office-product-visible").check();
  const createP = hxPost(page, "a=do_save");
  await page.getByRole("button", { name: "Save product" }).click();
  await createP;
  // The htmx HX-Redirect returns to the list (the URL drops the a=
  // param); the flash lands, and the new row is there with its
  // generated placeholder thumb.
  await expect(page).toHaveURL(/c=products/);
  await expect(page.locator("main > .flash-message")).toContainText(
    "Product created.",
  );
  const officeRow = page.locator("#product-list .myshop-row", {
    hasText: NEW_NAME,
  });
  await expect(officeRow).toBeVisible();
  await expect(officeRow.locator(".office-product-thumb")).toBeVisible();

  // It appears in the storefront's "All products" tab (the retired
  // `c=products` surface, now `c=home&tab=all`) for the store, at the
  // store currency's price (kinema: THB).
  await page.goto(`/?m=shop&c=home&tab=all&s=${STORE}`);
  const shopRow = page.locator(".myshop-table .myshop-row", { hasText: NEW_NAME });
  await expect(shopRow).toBeVisible();
  await expect(shopRow).toContainText("฿19.99");

  // Hygiene: delete the created product (the row's office wire — the
  // htmx HX-Redirect back to the list) so the schema stays census-shaped.
  await page.goto(`/?m=office&c=products&s=${STORE}`);
  const deleteP = hxPost(page, "a=do_delete");
  await page
    .locator("#product-list .myshop-row", { hasText: NEW_NAME })
    .locator(".office-delete-btn")
    .click();
  await deleteP;
  await expect(page).toHaveURL(/c=products/);
  await expect(page.locator("main > .flash-message")).toContainText(
    "Product deleted.",
  );
  await expect(page.locator("#product-list")).not.toContainText(NEW_NAME);
  await page.goto(`/?m=shop&c=home&tab=all&s=${STORE}`);
  await expect(
    page.locator(".myshop-table .myshop-row", { hasText: NEW_NAME }),
  ).toHaveCount(0);
});

// --- Act 3: the office light/dark preference -------------------------------
// the select applies live + persists across navigation (the localStorage
// key "theme", applied pre-paint by the office head IIFE) and does NOT
// leak into the storefront's pinned theme.
test("act 3 — office: light/dark persists across navigation (pre-paint) and does not leak to the storefront", async ({
  page,
}) => {
  // Deterministic first visit: pin the system scheme to light so the
  // IIFE's no-stored-value fallback (matchMedia) resolves to "default"
  // regardless of the box's OS preference.
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/?m=office&c=home");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "default");
  await expect(page.locator("#themeSelect")).toHaveValue("default");

  // Pick dark: it applies live (the data-theme + the .dark family
  // class, from the select's change handler).
  await page.locator("#themeSelect").selectOption("dark");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.locator("html")).toHaveClass(/dark/);

  // A different office screen loads dark pre-paint from localStorage:
  // the head IIFE is synchronous and runs before first paint, so at
  // domcontentloaded the document root already carries the dark theme +
  // class (assert the DOM state immediately — the select itself wires
  // only on DOM-ready, ahead of which its value still stands at the
  // server-rendered default).
  await page.goto("/?m=office&c=settings", { waitUntil: "domcontentloaded" });
  expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe(
    "dark",
  );
  expect(
    await page.evaluate(() =>
      document.documentElement.classList.contains("dark"),
    ),
  ).toBe(true);
  // The deferred DOM-ready wiring restored the select's value.
  await expect(page.locator("#themeSelect")).toHaveValue("dark");

  // The storefront is unaffected: its theme is the server-rendered pin
  // (the office IIFE is office-only — no "theme" localStorage read on
  // the storefront's wire).
  await page.goto("/?m=shop&c=home&s=altura");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "altura");
  await expect(page.locator("html")).not.toHaveClass(/dark/);

  // Hygiene: back to light (the fresh-context default the next act sees).
  await page.goto("/?m=office&c=home");
  await page.locator("#themeSelect").selectOption("default");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "default");
  await expect(page.locator("html")).not.toHaveClass(/dark/);
});

// --- Act 4: the en/th switch -------------------------------------------------
// the header chip toggles the mshop_lang cookie server-side (the
// switch_lang 302 to the Referer) and bounces back to the referring
// page; both surfaces' chrome copy follows it, and the chip always
// offers the opposite language.
test("act 4 — en/th: the header switcher round-trips both surfaces", async ({
  page,
  context,
}) => {
  // Storefront, fresh: English (no mshop_lang cookie → the server's
  // default).
  await page.goto("/?m=shop&c=home");
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await expect(page.locator(".shop-tabs .shop-tab").first()).toHaveText(
    "Featured",
  );
  await expect(page.locator("a.lang-switch")).toHaveText("TH");
  await expect(page.locator("a.lang-switch")).toHaveAttribute(
    "href",
    "?m=home&c=home&a=switch_lang&lang=th",
  );

  // To Thai: the classic navigation (the chip is a plain link) sets the
  // cookie + bounces back to the referring page; the visible chrome
  // copy switches to Thai, the store name (data) stands, and the chip
  // offers the opposite back.
  await page.click("a.lang-switch");
  await expect(page.locator("html")).toHaveAttribute("lang", "th");
  let langCookie = (await context.cookies()).find(
    (c) => c.name === "mshop_lang",
  );
  expect(langCookie, "mshop_lang cookie after toggling to th").toBeDefined();
  expect(langCookie?.value).toBe("th");
  await expect(page.locator(".shop-tabs .shop-tab").first()).toHaveText(
    "สินค้าเด่น",
  );
  await expect(page.locator(".header-title")).toHaveText("Altura Home Goods");
  await expect(page.locator("a.lang-switch")).toHaveText("EN");
  await expect(page.locator("a.lang-switch")).toHaveAttribute(
    "href",
    "?m=home&c=home&a=switch_lang&lang=en",
  );

  // Office surface: the th preference carries over (the cookie), the
  // office chrome is Thai; the same chip round-trips back to en.
  await page.goto("/?m=office&c=home");
  await expect(page.locator("html")).toHaveAttribute("lang", "th");
  await expect(page.locator(".office-home .card-title")).toHaveText("ร้านค้า");
  await expect(page.locator(".office-home .module-label").first()).toHaveText(
    "การตั้งค่า",
  );
  await page.click("a.lang-switch");
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  langCookie = (await context.cookies()).find((c) => c.name === "mshop_lang");
  expect(langCookie?.value).toBe("en");
  await expect(page.locator(".office-home .card-title")).toHaveText("Store");
  await expect(page.locator("a.lang-switch")).toHaveText("TH");
});

// --- Act 5: media -------------------------------------------------------------
// product images load: the correct source URL (the c=media route), the
// bytes decode in the browser at the census PNG's natural size, and the
// route itself serves the census bytes' exact size + content type (the
// deploy-smoke check 3 pin: media row 1 is the 142 813-byte PNG).
test("act 5 — media: the product image loads from the c=media route", async ({
  page,
}) => {
  await page.goto("/?m=shop&c=product&id=1&s=altura");
  const img = page.locator('img[alt="Table Lamp"]');
  await expect(img).toBeVisible();
  // The pinned URL shape: the relative c=media query on the same path.
  await expect(img).toHaveAttribute("src", "?m=shop&c=media&id=1");
  const natural = await img.evaluate(async (el) => {
    const i = el as HTMLImageElement;
    if (!i.complete) await i.decode();
    return { w: i.naturalWidth, h: i.naturalHeight };
  });
  expect(natural.w, "the census PNG's natural width").toBe(640);
  expect(natural.h, "the census PNG's natural height").toBe(480);

  // The route itself: the exact census byte size + the PNG content type.
  // (The CGI binary route carries no Content-Length header — Apache
  // answers chunked — so the pin is on the body size, not a transfer
  // header.)
  const res = await page.request.get("/?m=shop&c=media&id=1");
  expect(res.status(), "the media route serves 200").toBe(200);
  expect(res.headers()["content-type"]).toBe("image/png");
  expect((await res.body()).length).toBe(142813);

  // The office list thumb rides the same c=media seam.
  await page.goto("/?m=office&c=products&s=altura");
  const thumb = page.locator("#product-list .office-product-thumb").first();
  const thumbNatural = await thumb.evaluate(async (el) => {
    const i = el as HTMLImageElement;
    if (!i.complete) await i.decode();
    return i.naturalWidth;
  });
  expect(thumbNatural, "the office thumb decodes").toBeGreaterThan(0);
});

// --- Act 6: the header brand chip ------------------------------------------
// the top-left "MyShop" wordmark is a compact header chip (the
// language-switcher's bordered-chip treatment) linking back to the app's
// home (the m=home landing / published-store directory). From any surface
// the chip's href is the landing; clicking it lands on the directory.
test("act 6 — the header brand chip links back to the app home", async ({
  page,
}) => {
  // From a storefront page: the chip is a link to the landing.
  await page.goto("/?m=shop&c=home");
  const brand = page.locator(".site-header a.brand");
  await expect(brand).toHaveAttribute("href", "?m=home&c=home&a=home");
  await expect(brand).toContainText("MyShop");
  // Clicking lands on the app home (the published-store directory).
  await brand.click();
  await expect(page).toHaveURL(/\?m=home/);
  await expect(page.locator(".home-directory")).toBeVisible();
});
