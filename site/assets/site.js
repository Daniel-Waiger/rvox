// RVox website: the theme switch and the hero video. No library.
(function () {
  "use strict";
  var root = document.documentElement;

  // ---- theme: the system picks; the switch overrides and is remembered.
  function systemDark() {
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
  }
  function current() {
    var t = root.getAttribute("data-theme");
    return t === "dark" || t === "light" ? t : systemDark() ? "dark" : "light";
  }
  var button = document.getElementById("theme");
  if (button) {
    button.addEventListener("click", function () {
      var next = current() === "dark" ? "light" : "dark";
      root.setAttribute("data-theme", next);
      try {
        localStorage.setItem("rvox-theme", next);
      } catch (e) {}
    });
  }

  // ---- hero video: plays without sound when the visitor allows motion and has not asked
  // the browser to save data. The button stops and starts it. The picture shows otherwise.
  var video = document.getElementById("intro");
  var toggle = document.getElementById("intro-toggle");
  var state = document.getElementById("intro-state");
  if (video && toggle) {
    var calm = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)");
    var saving = navigator.connection && navigator.connection.saveData;
    var show = function () {
      var playing = !video.paused && !video.ended;
      toggle.textContent = playing ? "II" : "\u25B6";
      toggle.setAttribute("aria-label", playing ? "Pause the video" : "Play the video");
      if (state) state.textContent = playing ? "playing, no sound" : "paused";
    };
    toggle.addEventListener("click", function () {
      if (video.paused) video.play();
      else video.pause();
    });
    video.addEventListener("play", show);
    video.addEventListener("pause", show);
    if (!(calm && calm.matches) && !saving) {
      video.muted = true;
      var p = video.play();
      if (p && p.catch) p.catch(function () {});
    }
    if (calm && calm.addEventListener) {
      calm.addEventListener("change", function () {
        if (calm.matches) video.pause();
      });
    }
    show();
  }
})();
