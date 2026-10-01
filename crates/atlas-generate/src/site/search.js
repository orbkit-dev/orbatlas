// orbatlas site (decision-34): the search box. It reads search.json beside index.html once, on first
// use, and lists the entries whose name or key holds what was typed. No request leaves the site.
(function () {
  "use strict";
  var root = document.documentElement.getAttribute("data-root") || "";
  var input = document.getElementById("search");
  var box = document.getElementById("results");
  if (!input || !box) return;
  var entries = null;
  var picked = 0;

  function load(then) {
    if (entries) return then();
    var request = new XMLHttpRequest();
    request.open("GET", root + "search.json");
    request.onload = function () {
      try { entries = JSON.parse(request.responseText); } catch (e) { entries = []; }
      then();
    };
    request.onerror = function () { entries = []; then(); };
    request.send();
  }

  function text(tag, value, cls) {
    var el = document.createElement(tag);
    el.textContent = value;
    if (cls) el.className = cls;
    return el;
  }

  function show() {
    var q = input.value.trim().toLowerCase();
    box.textContent = "";
    if (!q) { box.hidden = true; return; }
    var hits = [];
    for (var i = 0; i < entries.length && hits.length < 50; i++) {
      var e = entries[i];
      if (e.name.toLowerCase().indexOf(q) >= 0 || e.key.toLowerCase().indexOf(q) >= 0) hits.push(e);
    }
    hits.sort(function (a, b) {
      var sa = a.name.toLowerCase().indexOf(q) === 0 ? 0 : 1;
      var sb = b.name.toLowerCase().indexOf(q) === 0 ? 0 : 1;
      return sa - sb || a.name.localeCompare(b.name);
    });
    if (!hits.length) box.appendChild(text("p", "Nothing matches."));
    hits.forEach(function (e, i) {
      var a = document.createElement("a");
      a.href = root + e.url;
      if (i === 0) a.className = "on";
      a.appendChild(text("span", e.name));
      a.appendChild(text("span", e.library + " · " + e.kind, "where"));
      box.appendChild(a);
    });
    picked = 0;
    box.hidden = false;
  }

  input.addEventListener("input", function () { load(show); });
  input.addEventListener("keydown", function (ev) {
    var links = box.querySelectorAll("a");
    if (ev.key === "Escape") { input.value = ""; box.hidden = true; input.blur(); return; }
    if (!links.length) return;
    if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
      ev.preventDefault();
      links[picked].className = "";
      picked = (picked + (ev.key === "ArrowDown" ? 1 : links.length - 1)) % links.length;
      links[picked].className = "on";
      links[picked].scrollIntoView({ block: "nearest" });
    } else if (ev.key === "Enter") {
      window.location.href = links[picked].href;
    }
  });
  document.addEventListener("keydown", function (ev) {
    if (ev.key === "/" && document.activeElement !== input) { ev.preventDefault(); input.focus(); }
  });
  document.addEventListener("click", function (ev) {
    if (ev.target !== input && !box.contains(ev.target)) box.hidden = true;
  });
})();
