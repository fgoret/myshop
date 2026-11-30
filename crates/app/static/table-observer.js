// The myshop list-table's on-demand chunk trigger (copied from
// spider7's bank 27, ADR-0010's 2026-11-24 amendment — the
// `myshop-table*` markers re-prefix the source's `bank-table*`):
// the bottom sentinel's `hx-trigger="intersect"` fires only when the
// sentinel comes within 500px of the table's
// `.myshop-table-scroll` region's visible bottom — scroll proximity,
// not DOM insertion (the retired `hx-trigger="load"` eager cascade).
// One IntersectionObserver at a time, rooted on the sentinel's own
// scroll region (a selector-form resubmit swaps in a fresh region
// node, so the observer is rebuilt on every `htmx:afterSwap` over
// the live DOM); the end marker's missing `hx-get` stops the
// series. No dependencies beyond htmx; off list screens it is a
// no-op (no sentinel to observe).
(function () {
  var io = null;
  function observe() {
    var sentinel = document.getElementById("myshop-table-sentinel");
    if (!sentinel || !sentinel.getAttribute("hx-get")) return; // end marker, or no table
    if (io) io.disconnect();
    io = new IntersectionObserver(
      function (entries) {
        for (var i = 0; i < entries.length; i++) {
          if (!entries[i].isIntersecting) continue;
          io.unobserve(entries[i].target); // one fetch per node; the swap's
          entries[i].target.dispatchEvent( // re-attach moves to the next
            new CustomEvent("intersect"), // sentinel
          );
        }
      },
      { root: sentinel.closest(".myshop-table-scroll"), rootMargin: "0px 0px 500px 0px", threshold: 0 },
    );
    io.observe(sentinel);
  }
  document.addEventListener("htmx:afterSwap", observe);
  observe(); // the first page's server-rendered sentinel
})();
