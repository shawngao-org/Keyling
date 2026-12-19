// Example sandboxed JavaScript translation plugin for Keyling
// Loaded via boa_engine with strict execution limits.
//
// Manifest metadata exported via global `pluginMeta`:
var pluginMeta = {
  id: "sample-js-phrasebook",
  name: "Sample JS Idiom Helper",
  version: "1.0.0",
  kind: "traditional",
  enabled: true,
  priority: 50,
  requires_network: false
};

var PHRASES = {
  "你好世界": { translation: "Hello, World!", ipa: "/həˈloʊ wɜːrld/", pos: "phrase", meaning: "程序员经典问候语" },
  "加油": { translation: "Keep it up! / You got this!", ipa: "/kiːp ɪt ʌp/", pos: "interj.", meaning: "鼓励用语" },
  "没问题": { translation: "No problem!", ipa: "/noʊ ˈprɑːbləm/", pos: "phrase", meaning: "表示同意或轻松应对" }
};

function translate(text, sourceLang, targetLang) {
  if (targetLang !== "en") {
    return "";
  }
  var hit = PHRASES[text];
  if (!hit) {
    return "";
  }
  return JSON.stringify(hit);
}
