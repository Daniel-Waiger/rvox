// RVox website, the manual: the search over all chapters, and the room that the header
// takes from a link to a place in the page. No library.
(function () {
  "use strict";
  var root = document.documentElement;

  // ---- the header stays at the top on a wide screen and can have one or two rows.
  var header = document.querySelector(".top");
  function room() {
    if (!header) return;
    var stays = getComputedStyle(header).position === "sticky";
    var height = stays ? header.offsetHeight : 0;
    root.style.scrollPaddingTop = height + 16 + "px";
    root.style.setProperty("--m-top", height + 16 + "px");
  }
  room();
  window.addEventListener("resize", room);
  window.addEventListener("load", room);

  // ---- on a narrow screen the side menu is above the text: close it before a jump.
  var side = document.getElementById("m-side");
  if (side) {
    side.addEventListener("click", function (e) {
      var a = e.target.closest("a");
      if (a && !window.matchMedia("(min-width: 901px)").matches) side.open = false;
    });
  }

  // ---- search. The index is a script, so it also loads for a page opened from the disk.
  var box = document.getElementById("m-q");
  var list = document.getElementById("m-results");
  var status = document.getElementById("m-status");
  if (!box || !list || !status) return;
  var MAX = 30, data = null, loading = false;

  function load() {
    if (data || loading) return;
    loading = true;
    var s = document.createElement("script");
    s.src = "search-index.js";
    s.charset = "utf-8";
    s.onload = function () {
      data = window.RVOX_SEARCH;
      data.sections.forEach(function (u) {
        u.low = u[3].toLowerCase();
        u.head = u[2].toLowerCase();
      });
      run();
    };
    s.onerror = function () {
      loading = false;
      status.textContent = "The search index did not load.";
    };
    document.head.appendChild(s);
  }

  // A typed word matches a word of the text, or the start of a longer word.
  function pattern(word) {
    var safe = word.replace(/[.*+?^${}()|[\]\\\/]/g, "\\$&");
    return (/^[\p{L}\p{N}]/u.test(word) ? "(^|[^\\p{L}\\p{N}])" : "()") + "(" + safe + ")";
  }

  function snippet(text, patterns) {
    var low = text.toLowerCase(), at = -1;
    patterns.forEach(function (p) {
      var m = new RegExp(p, "u").exec(low);
      if (m && (at < 0 || m.index + m[1].length < at)) at = m.index + m[1].length;
    });
    var from = Math.max(0, at - 50);
    if (from > 0) from = text.indexOf(" ", from) + 1 || from;
    var to = Math.min(text.length, from + 150);
    return (from > 0 ? "… " : "") + text.slice(from, to) + (to < text.length ? " …" : "");
  }

  // Put `text` into `el`, with <mark> around the places that match.
  function marked(el, text, patterns) {
    var low = text.toLowerCase(), spans = [], last = 0;
    patterns.forEach(function (p) {
      var re = new RegExp(p, "gu"), m;
      while ((m = re.exec(low))) spans.push([m.index + m[1].length, m.index + m[0].length]);
    });
    spans.sort(function (a, b) { return a[0] - b[0]; });
    spans.forEach(function (s) {
      if (s[0] < last) return;
      el.appendChild(document.createTextNode(text.slice(last, s[0])));
      var mark = document.createElement("mark");
      mark.textContent = text.slice(s[0], s[1]);
      el.appendChild(mark);
      last = s[1];
    });
    el.appendChild(document.createTextNode(text.slice(last)));
    return el;
  }

  function span(cls) {
    var el = document.createElement("span");
    el.className = cls;
    return el;
  }

  function run() {
    var words = box.value.toLowerCase().split(/\s+/).filter(Boolean);
    list.textContent = "";
    if (!words.length) {
      status.textContent = "";
      return;
    }
    if (!data) {
      status.textContent = "Loading the index …";
      load();
      return;
    }
    var patterns = words.map(pattern);
    var tests = patterns.map(function (p) { return new RegExp(p, "u"); });
    var found = [];
    data.sections.forEach(function (u, order) {
      var inHead = 0;
      for (var i = 0; i < tests.length; i++) {
        var h = tests[i].test(u.head);
        if (!h && !tests[i].test(u.low)) return;
        if (h) inHead++;
      }
      found.push({ u: u, score: inHead, order: order });
    });
    // Sections with more of the words in the heading come first, then the order of the manual.
    found.sort(function (a, b) { return b.score - a.score || a.order - b.order; });
    status.textContent = !found.length ? "No section has all these words."
      : found.length === 1 ? "1 section."
      : found.length > MAX ? "The first " + MAX + " of " + found.length + " sections."
      : found.length + " sections.";
    found.slice(0, MAX).forEach(function (f) {
      var u = f.u, chapter = data.chapters[u[0]];
      var li = document.createElement("li"), a = document.createElement("a");
      a.href = chapter[0] + (u[1] ? "#" + u[1] : "");
      a.appendChild(marked(span("t"), u[2], patterns));
      var name = span("c");
      name.textContent = chapter[1];
      a.appendChild(name);
      if (u[3]) a.appendChild(marked(span("s"), snippet(u[3], patterns), patterns));
      li.appendChild(a);
      list.appendChild(li);
    });
  }

  box.addEventListener("keydown", load);
  box.addEventListener("input", function () {
    load();
    run();
  });
  box.parentNode.addEventListener("keydown", function (e) {
    if (e.key !== "Escape" || !box.value) return;
    e.preventDefault();
    box.value = "";
    run();
    box.focus();
  });
  if (box.value) run(); // a browser can bring the words back with "Back"
})();
