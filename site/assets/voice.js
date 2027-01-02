// RVox: the "Voice on / off" button of the tutorial videos. No library.
//
// A video with the attribute data-voice (the address of an audio file) gets a button. The videos
// have no sound: the voice is a separate file that follows the video (play, pause, seek, speed). It is off until the
// reader clicks the button, and nothing is downloaded before that. The choice is stored.
// The website and the one-page manual use this same file.
(function () {
  "use strict";

  var KEY = "rvox-voice";
  var DRIFT = 0.15; // seconds that the voice may differ from the video
  var HINT = "Computer voice that reads the captions. This button controls the voice; " +
    "the mute control of the video does not.";

  var videos = document.querySelectorAll("video[data-voice]");
  if (!videos.length || !window.Audio) return;

  var on = false;
  try { on = window.localStorage.getItem(KEY) === "1"; } catch (e) {}

  var players = [];
  var speaking = null; // the one player that may be heard

  var style = document.createElement("style");
  style.textContent =
    ".rv-voice{display:inline-block;font:inherit;font-size:14px;line-height:1.2;min-height:40px;min-width:7.5em;" +
    "margin:8px 0;padding:8px 16px;color:inherit;background:transparent;border:1px solid currentColor;" +
    "border-radius:4px;cursor:pointer;touch-action:manipulation}" +
    ".rv-voice[aria-pressed=true]{border-width:2px;padding:7px 15px;font-weight:600;" +
    "background:rgba(127,127,127,.22)}" +
    ".rv-voice:focus-visible{outline:2px solid var(--accent,currentColor);outline-offset:3px}" +
    ".rv-voice:disabled{cursor:default;opacity:.65}" +
    "@media print{.rv-voice{display:none}}";
  document.head.appendChild(style);

  function label(p) {
    var b = p.button;
    if (p.failed) {
      b.textContent = "Voice not available";
      b.disabled = true;
      b.setAttribute("aria-pressed", "false");
      return;
    }
    var pressed = on && !p.blocked;
    b.textContent = pressed ? "Voice off" : "Voice on";
    b.setAttribute("aria-pressed", pressed ? "true" : "false");
  }

  function labels() { players.forEach(label); }

  function fail(p) {
    p.failed = true;
    if (p.audio) p.audio.pause();
    if (speaking === p) speaking = null;
    label(p);
  }

  // Put the voice at the time and the speed of the video.
  function align(p, force) {
    var a = p.audio, v = p.video;
    if (a.playbackRate !== v.playbackRate) a.playbackRate = v.playbackRate;
    if (a.readyState < 1) return; // "loadedmetadata" aligns it
    if (force || (!a.seeking && Math.abs(a.currentTime - v.currentTime) > DRIFT)) {
      a.currentTime = v.currentTime;
    }
  }

  function load(p) {
    if (p.audio || p.failed) return;
    var a = new Audio();
    a.preload = "auto";
    a.addEventListener("error", function () { fail(p); });
    a.addEventListener("loadedmetadata", function () { align(p, true); });
    a.src = p.video.getAttribute("data-voice");
    p.audio = a;
  }

  function running(v) { return !v.paused && !v.ended && !v.seeking && v.readyState >= 3; }

  function start(p) {
    var promise = p.audio.play();
    if (!promise) return;
    promise.then(function () {
      if (p.blocked) { p.blocked = false; label(p); }
      // The video may have stopped while the voice started.
      if (!on || speaking !== p || p.video.paused) p.audio.pause();
    }, function (error) {
      if (error && error.name === "AbortError") return; // a pause came first
      if (error && error.name === "NotAllowedError") { p.blocked = true; label(p); return; }
      fail(p);
    });
  }

  // Make the voice do what the video does.
  function follow(p, force) {
    if (!p.audio || p.failed) return;
    if (!on || speaking !== p) { p.audio.pause(); return; }
    align(p, force);
    var v = p.video;
    var past = p.audio.duration && v.currentTime >= p.audio.duration - 0.05;
    if (!running(v) || past) { p.audio.pause(); return; }
    if (p.audio.paused && !p.blocked) start(p);
  }

  // This video is now the one that is heard; the others are silent.
  function take(p) {
    speaking = p;
    players.forEach(function (other) {
      if (other !== p && other.audio) other.audio.pause();
    });
  }

  function choose(value) {
    on = value;
    try { window.localStorage.setItem(KEY, value ? "1" : "0"); } catch (e) {}
  }

  function click(p) {
    if (p.failed) return;
    if (on && !p.blocked) {
      choose(false);
      players.forEach(function (other) { if (other.audio) other.audio.pause(); });
    } else {
      choose(true);
      p.blocked = false;
      load(p);
      var playing = null;
      players.forEach(function (other) { if (!playing && !other.video.paused) playing = other; });
      if (!p.video.paused || !playing) {
        take(p);
      } else {
        load(playing);
        take(playing);
        follow(playing, true);
      }
      if (p.video.paused) {
        // Some phones allow sound only from a click: start and stop the voice here, silently.
        p.audio.muted = true;
        var promise = p.audio.play();
        var done = function () {
          p.audio.muted = false;
          if (p.video.paused || speaking !== p) p.audio.pause();
          else follow(p, true);
        };
        if (promise) promise.then(done, function () { p.audio.muted = false; });
        else done();
      } else {
        follow(p, true);
      }
    }
    labels();
  }

  Array.prototype.forEach.call(videos, function (video) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = "rv-voice";
    button.title = HINT;
    var p = { video: video, button: button, audio: null, failed: false, blocked: false };
    players.push(p);
    video.parentNode.insertBefore(button, video.nextSibling);
    button.addEventListener("click", function () { click(p); });

    video.addEventListener("play", function () {
      if (!on) return;
      load(p);
      take(p);
      follow(p, true);
    });
    video.addEventListener("playing", function () { follow(p, true); });
    ["pause", "waiting", "ended", "emptied"].forEach(function (name) {
      video.addEventListener(name, function () { if (p.audio) p.audio.pause(); });
    });
    video.addEventListener("seeking", function () {
      if (p.audio) { p.audio.pause(); align(p, true); }
    });
    video.addEventListener("seeked", function () { follow(p, true); });
    video.addEventListener("ratechange", function () { if (p.audio) align(p, false); });
    video.addEventListener("timeupdate", function () { follow(p, false); });
    label(p);
  });
})();
