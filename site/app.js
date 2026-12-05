// Qassa download page: picks the right download for this computer, switches
// between English and Arabic, and lets people copy the commands.
// No trackers. The only outside request is GitHub's public API, to find the
// newest release; without it every link still goes to the releases page.
(function () {
  "use strict";

  var REPO = "yasserlhmd/Qassa";
  var LATEST = "https://github.com/" + REPO + "/releases/latest";
  // Microsoft Store page: fill in once Qassa is in the Store (e.g.
  // "https://apps.microsoft.com/detail/9XXXXXXXXXXX"). Empty hides the Store line.
  var STORE_URL = "";

  var T = {
    en: {
      name: "Qassa",
      tagline: "A free video editor for content creators",
      lead: "Cut your videos, add captions, music and titles, and make them ready for TikTok, Reels, Shorts and YouTube. In Arabic and English. AI features run on your own computer.",
      download: "Download Qassa",
      downloadFor: "Download for {os}",
      other: "Other ways to get Qassa",
      installer: "Installer",
      terminal: "In Terminal:",
      store: "Get it from the Microsoft Store",
      macChip: "(Apple M1 or newer)",
      diskImage: "Disk image",
      macNote: "First time: open Qassa, then System Settings → Privacy & Security → Open Anyway. (Qassa is not signed by Apple yet.)",
      anyLinux: "any Linux",
      download1: "Download",
      appimageNote: "Then right-click it → Properties → allow running as a program, and double-click it.",
      updates: "Qassa updates itself when a new version is out.",
      allReleases: "All versions and checksums",
      free: "Free and open source (GPL-3.0).",
      source: "Source code",
      help: "Help and bug reports",
      privacy: "This page has no ads, no cookies and no tracking.",
      version: "Version {v}",
      noteWindows: "Double-click the file you downloaded to install. Windows 10 or 11, 64-bit.",
      noteMac: "For Macs with Apple M1 or newer. First time: open Qassa, then System Settings → Privacy & Security → Open Anyway.",
      noteLinux: "AppImage, works on any Linux. Allow it to run as a program, then double-click it. Other choices are below.",
      notePhone: "Qassa is for computers (Windows, macOS, Linux). Open this page on your computer to download it.",
      noteOther: "Pick your computer below.",
      copy: "Copy",
      copied: "Copied",
      switchTo: "العربية"
    },
    ar: {
      name: "قصّة",
      tagline: "محرر فيديو مجاني لصناع المحتوى",
      lead: "قص فيديوهاتك، وأضف الكلام المكتوب والموسيقى والعناوين، وجهزها لتيك توك وريلز وشورتس ويوتيوب. بالعربي والإنجليزي. ميزات الذكاء الاصطناعي تعمل على جهازك أنت.",
      download: "حمّل قصّة",
      downloadFor: "حمّل لـ {os}",
      other: "طرق أخرى للحصول على قصّة",
      installer: "ملف التثبيت",
      terminal: "في الطرفية:",
      store: "حمّله من متجر مايكروسوفت",
      macChip: "(أجهزة Apple M1 أو أحدث)",
      diskImage: "ملف dmg",
      macNote: "أول مرة: افتح قصّة، ثم إعدادات النظام ← الخصوصية والأمان ← افتح على أي حال. (قصّة غير موقّع من Apple بعد.)",
      anyLinux: "أي توزيعة لينكس",
      download1: "تحميل",
      appimageNote: "بعدها اضغط عليه بالزر الأيمن ← خصائص ← اسمح بتشغيله كبرنامج، ثم اضغط عليه مرتين.",
      updates: "قصّة يحدّث نفسه عندما يصدر إصدار جديد.",
      allReleases: "كل الإصدارات وبصمات الملفات",
      free: "مجاني ومفتوح المصدر (GPL-3.0).",
      source: "الكود المصدري",
      help: "المساعدة والإبلاغ عن مشكلة",
      privacy: "هذه الصفحة بلا إعلانات ولا كوكيز ولا تتبع.",
      version: "الإصدار {v}",
      noteWindows: "اضغط مرتين على الملف الذي حمّلته لتثبيته. ويندوز 10 أو 11، 64 بت.",
      noteMac: "لأجهزة ماك بشريحة Apple M1 أو أحدث. أول مرة: افتح قصّة، ثم إعدادات النظام ← الخصوصية والأمان ← افتح على أي حال.",
      noteLinux: "ملف AppImage يعمل على أي لينكس. اسمح بتشغيله كبرنامج ثم اضغط عليه مرتين. باقي الخيارات بالأسفل.",
      notePhone: "قصّة للكمبيوتر (ويندوز، ماك، لينكس). افتح هذه الصفحة على جهاز الكمبيوتر لتحميله.",
      noteOther: "اختر جهازك من القائمة بالأسفل.",
      copy: "نسخ",
      copied: "تم النسخ",
      switchTo: "English"
    }
  };

  // ---- which computer ------------------------------------------------------
  function detectOS() {
    var uad = navigator.userAgentData;
    var p = ((uad && uad.platform) || navigator.platform || "").toLowerCase();
    var ua = navigator.userAgent.toLowerCase();
    if (/android|iphone|ipad|ipod/.test(ua) || (uad && uad.mobile)) return "phone";
    // iPadOS reports itself as a Mac, but has a touch screen.
    if (/mac/.test(p) && navigator.maxTouchPoints > 1) return "phone";
    if (/win/.test(p) || /windows/.test(ua)) return "windows";
    if (/mac/.test(p) || /mac os x/.test(ua)) return "mac";
    if (/linux|x11|cros/.test(p) || /linux|x11/.test(ua)) return "linux";
    return "other";
  }
  var os = detectOS();
  var OS_NAME = { windows: "Windows", mac: "macOS", linux: "Linux" };
  var PRIMARY_ASSET = { windows: "exe", mac: "dmg", linux: "appimage" };

  // ---- release files (filled from GitHub when it answers) -----------------
  var assets = {};
  var version = "";
  var MATCH = {
    exe: /-setup\.exe$/,
    msi: /\.msi$/,
    dmg: /\.dmg$/,
    appimage: /\.AppImage$/,
    deb: /\.deb$/,
    rpm: /\.rpm$/
  };

  // ---- language ------------------------------------------------------------
  var lang = "en";
  try {
    lang = localStorage.getItem("qassa-lang") || "";
  } catch (e) { lang = ""; }
  if (lang !== "en" && lang !== "ar") {
    lang = /^ar\b/i.test(navigator.language || "") ? "ar" : "en";
  }

  function t(key, vars) {
    var s = (T[lang] && T[lang][key]) || T.en[key] || key;
    if (vars) for (var k in vars) s = s.replace("{" + k + "}", vars[k]);
    return s;
  }

  function render() {
    var html = document.documentElement;
    html.lang = lang;
    html.dir = lang === "ar" ? "rtl" : "ltr";
    document.title = lang === "ar" ? "حمّل قصّة" : "Download Qassa";

    var nodes = document.querySelectorAll("[data-i18n]");
    for (var i = 0; i < nodes.length; i++) nodes[i].textContent = t(nodes[i].getAttribute("data-i18n"));

    var langBtn = document.getElementById("lang");
    langBtn.textContent = t("switchTo");
    langBtn.lang = lang === "ar" ? "en" : "ar";

    // The big button.
    var primary = document.getElementById("primary");
    var label = document.getElementById("primary-label");
    var note = document.getElementById("primary-note");
    if (OS_NAME[os]) {
      label.textContent = t("downloadFor", { os: OS_NAME[os] });
      primary.href = assets[PRIMARY_ASSET[os]] || LATEST;
      note.textContent = t("note" + os.charAt(0).toUpperCase() + os.slice(1));
      primary.hidden = false;
    } else {
      label.textContent = t("download");
      primary.href = "#other-title";
      primary.hidden = os === "phone";
      note.textContent = t(os === "phone" ? "notePhone" : "noteOther");
    }
    document.getElementById("version").textContent = version ? t("version", { v: version }) : "";

    // This computer's section first.
    var order = { windows: "os-windows", mac: "os-mac", linux: "os-linux" };
    var first = order[os] && document.getElementById(order[os]);
    if (first && first.parentNode.querySelector(".os") !== first) {
      first.parentNode.insertBefore(first, first.parentNode.querySelector(".os"));
    }

    var links = document.querySelectorAll("[data-asset]");
    for (var j = 0; j < links.length; j++) {
      var a = assets[links[j].getAttribute("data-asset")];
      links[j].href = a || LATEST;
    }

    if (STORE_URL) {
      document.getElementById("store-item").hidden = false;
      document.getElementById("store-link").href = STORE_URL;
    }

    var buttons = document.querySelectorAll(".copy");
    for (var b = 0; b < buttons.length; b++) buttons[b].textContent = t("copy");
  }

  document.getElementById("lang").addEventListener("click", function () {
    lang = lang === "ar" ? "en" : "ar";
    try { localStorage.setItem("qassa-lang", lang); } catch (e) { /* private window: fine */ }
    render();
  });

  // ---- copy buttons next to commands ---------------------------------------
  var codes = document.querySelectorAll("code");
  for (var c = 0; c < codes.length; c++) {
    (function (code) {
      code.dir = "ltr";
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "copy";
      btn.addEventListener("click", function () {
        var done = function () {
          btn.textContent = t("copied");
          setTimeout(function () { btn.textContent = t("copy"); }, 1500);
        };
        if (navigator.clipboard) navigator.clipboard.writeText(code.textContent).then(done, function () {});
      });
      var wrap = document.createElement("span");
      wrap.className = "cmd";
      code.parentNode.insertBefore(wrap, code);
      wrap.appendChild(code);
      wrap.appendChild(btn);
    })(codes[c]);
  }

  render();

  // ---- newest release from GitHub ------------------------------------------
  if (window.fetch) {
    fetch("https://api.github.com/repos/" + REPO + "/releases/latest", {
      headers: { Accept: "application/vnd.github+json" },
      referrerPolicy: "no-referrer",
      credentials: "omit"
    })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (rel) {
        if (!rel || !rel.assets) return;
        version = String(rel.tag_name || "").replace(/^v/, "");
        rel.assets.forEach(function (a) {
          for (var key in MATCH) {
            if (MATCH[key].test(a.name) && !assets[key]) assets[key] = a.browser_download_url;
          }
        });
        render();
      })
      .catch(function () { /* offline or rate-limited: links stay on the releases page */ });
  }
})();
