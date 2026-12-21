// Built-in offline everyday spoken Chinese -> English phrasebook plugin for Keyling.
// Loaded via sandboxed boa_engine with zero network overhead (<0.1ms).
var pluginMeta = {
  id: "sample-js-phrasebook",
  name: "Offline Spoken Phrasebook",
  version: "1.1.0",
  kind: "traditional",
  enabled: true,
  priority: 50,
  requires_network: false
};

var PHRASES = {
  "你好世界": { translation: "Hello, World!", ipa: "/həˈloʊ wɜːrld/", pos: "phrase", meaning: "程序员经典问候语" },
  "加油": { translation: "Keep it up! / You got this!", ipa: "/kiːp ɪt ʌp/", pos: "interj.", meaning: "鼓励用语" },
  "没问题": { translation: "No problem!", ipa: "/noʊ ˈprɑːbləm/", pos: "phrase", meaning: "表示同意或轻松应对" },
  "我也不知道": { translation: "I don't know either", ipa: "/aɪ doʊnt noʊ ˈiːðər/", pos: "phrase", meaning: "表示自己也不清楚" },
  "我不知道": { translation: "I don't know", ipa: "/aɪ doʊnt noʊ/", pos: "phrase", meaning: "表示不清楚" },
  "不知道": { translation: "don't know / no idea", ipa: "/doʊnt noʊ/", pos: "phrase", meaning: "不清楚、不了解" },
  "没关系": { translation: "It doesn't matter / No worries", ipa: "/ɪt ˈdʌzənt ˈmætər/", pos: "phrase", meaning: "安慰或表示不介意" },
  "不好意思": { translation: "Excuse me / Sorry", ipa: "/ɪkˈskjuːz miː/", pos: "phrase", meaning: "客气致歉或打扰用语" },
  "对不起": { translation: "I'm sorry", ipa: "/aɪm ˈsɑːri/", pos: "phrase", meaning: "正式道歉" },
  "辛苦了": { translation: "Thanks for your hard work", ipa: "/θæŋks fɔːr jʊr hɑːrd wɜːrk/", pos: "phrase", meaning: "慰问他人辛劳" },
  "等一下": { translation: "Wait a moment / Hold on", ipa: "/weɪt ə ˈmoʊmənt/", pos: "phrase", meaning: "请稍等片刻" },
  "稍等": { translation: "Just a moment", ipa: "/dʒʌst ə ˈmoʊmənt/", pos: "phrase", meaning: "请稍候" },
  "稍等一下": { translation: "Just a moment, please", ipa: "/dʒʌst ə ˈmoʊmənt/", pos: "phrase", meaning: "请稍等片刻" },
  "等会儿": { translation: "In a moment / Later", ipa: "/ɪn ə ˈmoʊmənt/", pos: "phrase", meaning: "过一会儿" },
  "太好了": { translation: "That's great!", ipa: "/ðæts ɡreɪt/", pos: "phrase", meaning: "表示高兴或赞赏" },
  "太棒了": { translation: "Awesome! / Fantastic!", ipa: "/ˈɔːsəm/", pos: "phrase", meaning: "高度称赞" },
  "知道了": { translation: "Got it / Understood", ipa: "/ɡɑːt ɪt/", pos: "phrase", meaning: "表示明白" },
  "我知道了": { translation: "I got it / I see", ipa: "/aɪ ɡɑːt ɪt/", pos: "phrase", meaning: "表示已了解" },
  "好的": { translation: "Okay / Sure", ipa: "/oʊˈkeɪ/", pos: "interj.", meaning: "表示同意" },
  "好吧": { translation: "Alright / Fine", ipa: "/ɔːlˈraɪt/", pos: "interj.", meaning: "勉强或随和同意" },
  "没事": { translation: "It's fine / No worries", ipa: "/ɪts faɪn/", pos: "phrase", meaning: "表示没有问题" },
  "没事的": { translation: "It's totally fine", ipa: "/ɪts ˈtoʊtəli faɪn/", pos: "phrase", meaning: "安慰对方没关系" },
  "真的吗": { translation: "Really?", ipa: "/ˈriːəli/", pos: "phrase", meaning: "表示惊讶或确认" },
  "怎么了": { translation: "What's wrong? / What happened?", ipa: "/wʌts rɔːŋ/", pos: "phrase", meaning: "询问发生什么事" },
  "为什么": { translation: "Why?", ipa: "/waɪ/", pos: "adv.", meaning: "询问原因" },
  "怎么样": { translation: "How is it? / What do you think?", ipa: "/haʊ ɪz ɪt/", pos: "phrase", meaning: "征询意见或情况" },
  "我看一下": { translation: "Let me take a look", ipa: "/let miː teɪk ə lʊk/", pos: "phrase", meaning: "查看确认一下" },
  "我想一下": { translation: "Let me think about it", ipa: "/let miː θɪŋk/", pos: "phrase", meaning: "思考片刻" },
  "差不多": { translation: "Almost / About the same", ipa: "/ˈɔːlmoʊst/", pos: "phrase", meaning: "大致相近" },
  "不一定": { translation: "Not necessarily", ipa: "/nɑːt ˌnesəˈserəli/", pos: "phrase", meaning: "未必确定" },
  "有可能": { translation: "It's possible / Maybe", ipa: "/ɪts ˈpɑːsəbl/", pos: "phrase", meaning: "存在可能性" },
  "应该可以": { translation: "Should be fine / Probably yes", ipa: "/ʃʊd biː faɪn/", pos: "phrase", meaning: "大概率可行" },
  "无所谓": { translation: "It doesn't matter / Whatever", ipa: "/wʌtˈevər/", pos: "phrase", meaning: "表示不在意" },
  "随便": { translation: "Up to you / Whatever", ipa: "/ʌp tuː juː/", pos: "phrase", meaning: "随意、不拘" },
  "都可以": { translation: "Either is fine / Anything works", ipa: "/ˈiːðər ɪz faɪn/", pos: "phrase", meaning: "均可以接受" },
  "拜托了": { translation: "Please / I'm counting on you", ipa: "/pliːz/", pos: "phrase", meaning: "请求帮忙" },
  "谢谢你": { translation: "Thank you", ipa: "/θæŋk juː/", pos: "phrase", meaning: "表达感谢" },
  "非常感谢": { translation: "Thank you very much", ipa: "/θæŋk juː ˈveri mʌtʃ/", pos: "phrase", meaning: "诚挚感谢" },
  "不客气": { translation: "You're welcome", ipa: "/jʊr ˈwelkəm/", pos: "phrase", meaning: "回应感谢" },
  "晚上好": { translation: "Good evening", ipa: "/ɡʊd ˈiːvnɪŋ/", pos: "phrase", meaning: "晚间问候" },
  "早上好": { translation: "Good morning", ipa: "/ɡʊd ˈmɔːrnɪŋ/", pos: "phrase", meaning: "早间问候" },
  "下午好": { translation: "Good afternoon", ipa: "/ɡʊd ˌæftərˈnuːn/", pos: "phrase", meaning: "午后问候" },
  "晚安": { translation: "Good night", ipa: "/ɡʊd naɪt/", pos: "phrase", meaning: "睡前道别" },
  "回头见": { translation: "See you later", ipa: "/siː juː ˈleɪtər/", pos: "phrase", meaning: "稍后再见" },
  "明天见": { translation: "See you tomorrow", ipa: "/siː juː təˈmɑːroʊ/", pos: "phrase", meaning: "次日再见" },
  "一会儿见": { translation: "See you in a bit", ipa: "/siː juː ɪn ə bɪt/", pos: "phrase", meaning: "很快再见" },
  "路上小心": { translation: "Take care on your way", ipa: "/teɪk ker/", pos: "phrase", meaning: "叮嘱出行安全" },
  "注意安全": { translation: "Stay safe", ipa: "/steɪ seɪf/", pos: "phrase", meaning: "提醒注意安全" },
  "我觉得可以": { translation: "I think that works", ipa: "/aɪ θɪŋk ðæt wɜːrks/", pos: "phrase", meaning: "表示赞同方案" },
  "我也不确定": { translation: "I'm not sure either", ipa: "/aɪm nɑːt ʃʊr ˈiːðər/", pos: "phrase", meaning: "同样不确定" }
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
