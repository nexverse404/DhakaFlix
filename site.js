(function () {
  "use strict";

  /* ---------- Donation section: show only when all five addresses are set ---------- */
  var COINS = [
    { key: "USDT", name: "Tether USD", network: "Ethereum (ERC-20) / BNB (BEP-20)", icon: "assets/icons/usdt.svg", networkIcon: "assets/icons/eth.svg", qr: "assets/qr/usdt.png", scheme: "ethereum" },
    { key: "USDC", name: "USD Coin", network: "Ethereum (ERC-20) / BNB (BEP-20)", icon: "assets/icons/usdc.svg", networkIcon: "assets/icons/eth.svg", qr: "assets/qr/usdc.png", scheme: "ethereum" },
    { key: "BTC", name: "Bitcoin", network: "Bitcoin", icon: "assets/icons/btc.svg", networkIcon: "assets/icons/btc.svg", qr: "assets/qr/btc.png", scheme: "bitcoin" },
    { key: "LTC", name: "Litecoin", network: "Litecoin", icon: "assets/icons/ltc.svg", networkIcon: "assets/icons/ltc.svg", qr: "assets/qr/ltc.png", scheme: "litecoin" },
    { key: "ETH", name: "Ethereum", network: "Ethereum", icon: "assets/icons/eth.svg", networkIcon: "assets/icons/eth.svg", qr: "assets/qr/eth.png", scheme: "ethereum" }
  ];

  function clean(value) {
    return typeof value === "string" ? value.trim() : "";
  }

  function looksLikeAddress(value) {
    return value.length >= 20 && value.length <= 128 && !/\s/.test(value);
  }

  var cfg = window.DHAKAFLIX_DONATION || {};
  var ready = COINS.every(function (coin) {
    return looksLikeAddress(clean(cfg[coin.key]));
  });

  var donateSection = document.getElementById("donate");
  var donateLink = document.getElementById("nav-donate");
  var picker = document.getElementById("donate-coins");
  var detail = document.getElementById("donate-detail");

  var selectedKey = COINS[0].key;

  function copyAddress(text, button) {
    function done(ok) {
      button.textContent = ok ? "Copied" : "Select and copy";
      window.setTimeout(function () {
        button.textContent = "Copy address";
      }, 1800);
    }
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(
        function () { done(true); },
        function () { done(false); }
      );
      return;
    }
    var area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    var ok = false;
    try { ok = document.execCommand("copy"); } catch (error) { ok = false; }
    document.body.removeChild(area);
    done(ok);
  }

  function renderPicker() {
    if (!picker) return;
    picker.innerHTML = "";
    COINS.forEach(function (coin) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "coin-pill" + (coin.key === selectedKey ? " is-active" : "");
      btn.setAttribute("role", "tab");
      btn.setAttribute("aria-selected", coin.key === selectedKey ? "true" : "false");
      btn.dataset.key = coin.key;

      var img = document.createElement("img");
      img.src = coin.icon;
      img.alt = "";
      img.width = 22;
      img.height = 22;
      btn.appendChild(img);

      var span = document.createElement("span");
      span.textContent = coin.key;
      btn.appendChild(span);

      btn.addEventListener("click", function () {
        selectedKey = coin.key;
        renderPicker();
        renderDetail();
      });
      picker.appendChild(btn);
    });
  }

  function renderDetail() {
    if (!detail) return;
    var coin = COINS.filter(function (c) { return c.key === selectedKey; })[0];
    var address = clean(cfg[coin.key]);
    detail.innerHTML = "";

    var head = document.createElement("div");
    head.className = "detail-head";

    var icon = document.createElement("img");
    icon.src = coin.icon;
    icon.alt = coin.name;
    icon.width = 40;
    icon.height = 40;
    icon.className = "detail-icon";
    head.appendChild(icon);

    var info = document.createElement("div");
    info.className = "detail-info";
    var title = document.createElement("p");
    title.className = "detail-title";
    title.textContent = coin.name;
    var net = document.createElement("p");
    net.className = "detail-network";
    var netIcon = document.createElement("img");
    netIcon.src = coin.networkIcon;
    netIcon.alt = "";
    netIcon.width = 14;
    netIcon.height = 14;
    net.appendChild(netIcon);
    net.appendChild(document.createTextNode(" " + coin.network));
    info.appendChild(title);
    info.appendChild(net);
    head.appendChild(info);
    detail.appendChild(head);

    var addrBox = document.createElement("div");
    addrBox.className = "detail-address";
    var code = document.createElement("code");
    code.textContent = address;
    addrBox.appendChild(code);

    var qr = document.createElement("img");
    qr.src = coin.qr;
    qr.alt = "QR code for " + coin.key + " address";
    qr.className = "detail-qr";
    addrBox.appendChild(qr);
    detail.appendChild(addrBox);

    var actions = document.createElement("div");
    actions.className = "detail-actions";
    var copy = document.createElement("button");
    copy.type = "button";
    copy.className = "btn-copy";
    copy.textContent = "Copy address";
    copy.addEventListener("click", function () { copyAddress(address, copy); });
    actions.appendChild(copy);

    var qrBtn = document.createElement("a");
    qrBtn.className = "btn-qr";
    qrBtn.href = coin.qr;
    qrBtn.download = coin.key.toLowerCase() + "-address-qr.png";
    qrBtn.textContent = "Save QR";
    actions.appendChild(qrBtn);
    detail.appendChild(actions);

    var hint = document.createElement("p");
    hint.className = "detail-hint";
    hint.textContent = "Scan with a " + coin.name + " wallet on " + coin.network + ", or copy the address above. The same address works for USDT/USDC on Ethereum (ERC-20) and BNB Smart Chain (BEP-20). Send only on a supported network.";
    detail.appendChild(hint);
  }

  if (ready && donateSection && picker && detail) {
    donateSection.hidden = false;
    if (donateLink) donateLink.hidden = false;
    renderPicker();
    renderDetail();
  } else {
    if (donateSection) donateSection.hidden = true;
    if (donateLink) donateLink.hidden = true;
  }

  /* ---------- Calm motion: reveal sections as they enter the viewport ---------- */
  var reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var revealItems = document.querySelectorAll("[data-reveal]");
  if (reduceMotion || !("IntersectionObserver" in window)) {
    revealItems.forEach(function (el) { el.classList.add("is-visible"); });
  } else {
    var observer = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-visible");
          observer.unobserve(entry.target);
        }
      });
    }, { rootMargin: "0px 0px -8% 0px", threshold: 0.08 });
    revealItems.forEach(function (el) { observer.observe(el); });
  }

  /* ---------- Missing screenshot fallback ---------- */
  document.querySelectorAll("img[data-shot]").forEach(function (img) {
    function fail() {
      var frame = img.closest(".shot");
      if (frame) frame.classList.add("shot--empty");
      img.remove();
    }
    img.addEventListener("error", fail);
    if (img.complete && img.naturalWidth === 0) fail();
  });

  /* ---------- Mobile menu ---------- */
  var toggle = document.getElementById("menu-toggle");
  var menu = document.getElementById("site-menu");
  if (toggle && menu) {
    toggle.addEventListener("click", function () {
      var open = menu.classList.toggle("is-open");
      toggle.setAttribute("aria-expanded", open ? "true" : "false");
    });
    menu.addEventListener("click", function (event) {
      if (event.target.closest("a")) {
        menu.classList.remove("is-open");
        toggle.setAttribute("aria-expanded", "false");
      }
    });
  }

  /* ---------- Current year in footer ---------- */
  var year = document.getElementById("year");
  if (year) year.textContent = String(new Date().getFullYear());
})();
