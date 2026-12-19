use std::collections::HashMap;

struct EmojiSpec {
    emoji: &'static str,
    zh_words: &'static [&'static str],
    pinyins: &'static [&'static str],
    en_words: &'static [&'static str],
}

const EMOJI_TABLE: &[EmojiSpec] = &[
    // Faces & Expressions
    EmojiSpec { emoji: "😄", zh_words: &["开心", "高兴", "笑", "哈哈", "微笑", "快乐"], pinyins: &["kaixin", "gaoxing", "xiao", "haha", "weixiao", "kuaile", "emoji", "biaoqing"], en_words: &["happy", "smile", "grin", "joy", "emoji"] },
    EmojiSpec { emoji: "😂", zh_words: &["笑哭", "哈哈", "笑死", "大笑", "搞笑", "开心"], pinyins: &["xiaoku", "haha", "xiaosi", "daxiao", "gaoxiao", "hahaha", "emoji", "biaoqing"], en_words: &["laugh", "lol", "lmao", "rofl", "haha", "funny", "emoji"] },
    EmojiSpec { emoji: "😊", zh_words: &["微笑", "开心", "害羞", "谢谢", "温和"], pinyins: &["weixiao", "kaixin", "haixiu"], en_words: &["blush", "smile", "happy", "pleased"] },
    EmojiSpec { emoji: "🥹", zh_words: &["感动", "委屈", "泪目"], pinyins: &["gandong", "weiqu", "leimu"], en_words: &["touched", "teary", "aww"] },
    EmojiSpec { emoji: "😍", zh_words: &["喜欢", "爱你", "花痴", "爱", "心动"], pinyins: &["xihuan", "aini", "huachi", "xindong"], en_words: &["love", "heart_eyes", "adore", "crush"] },
    EmojiSpec { emoji: "🥰", zh_words: &["喜欢", "甜蜜", "幸福", "可爱"], pinyins: &["xihuan", "tianmi", "xingfu", "keai"], en_words: &["lovely", "love", "sweet", "cute"] },
    EmojiSpec { emoji: "😘", zh_words: &["亲亲", "亲", "么么哒", "飞吻"], pinyins: &["qinqin", "qin", "memeda", "feiwen"], en_words: &["kiss", "mwah"] },
    EmojiSpec { emoji: "😎", zh_words: &["酷", "帅", "墨镜", "厉害", "牛"], pinyins: &["ku", "shuai", "mojing", "lihai"], en_words: &["cool", "sunglasses", "awesome"] },
    EmojiSpec { emoji: "🤔", zh_words: &["思考", "想想", "疑问", "奇怪"], pinyins: &["sikao", "xiangxiang", "yiwen", "qiguai", "emoji", "biaoqing"], en_words: &["think", "thinking", "hmm", "wonder"] },
    EmojiSpec { emoji: "😅", zh_words: &["尴尬", "汗", "流汗", "苦笑", "哈哈"], pinyins: &["ganga", "han", "liuhan", "kuxiao"], en_words: &["sweat", "awkward", "nervous", "phew"] },
    EmojiSpec { emoji: "😭", zh_words: &["哭", "大哭", "难过", "伤心", "悲伤", "泪"], pinyins: &["ku", "daku", "nanguo", "shangxin", "beishang", "wuwu"], en_words: &["cry", "sob", "sad", "tears"] },
    EmojiSpec { emoji: "😢", zh_words: &["难过", "伤心", "哭", "遗憾"], pinyins: &["nanguo", "shangxin", "yihan"], en_words: &["sad", "cry", "sorry"] },
    EmojiSpec { emoji: "😡", zh_words: &["生气", "愤怒", "气死", "怒"], pinyins: &["shengqi", "fennu", "qisi", "nu"], en_words: &["angry", "mad", "rage", "furious"] },
    EmojiSpec { emoji: "😱", zh_words: &["害怕", "惊恐", "吓死", "震惊", "天哪"], pinyins: &["haipa", "jingkong", "xiasi", "zhenjing", "tianna"], en_words: &["scared", "scream", "shock", "omg"] },
    EmojiSpec { emoji: "😮", zh_words: &["惊讶", "哇", "吃惊"], pinyins: &["jingya", "wa", "chijing"], en_words: &["wow", "surprised", "oh"] },
    EmojiSpec { emoji: "😴", zh_words: &["睡觉", "困", "晚安", "睡"], pinyins: &["shuijiao", "kun", "wanan", "shui"], en_words: &["sleep", "sleepy", "tired", "zzz", "goodnight"] },
    EmojiSpec { emoji: "😑", zh_words: &["无语", "面无表情", "冷漠"], pinyins: &["wuyu", "lengmo"], en_words: &["speechless", "meh", "blank"] },
    EmojiSpec { emoji: "🙄", zh_words: &["白眼", "无语", "翻白眼"], pinyins: &["baiyan", "wuyu", "fanbaiyan"], en_words: &["eyeroll", "whatever", "annoyed"] },
    EmojiSpec { emoji: "😏", zh_words: &["得意", "坏笑", "哼"], pinyins: &["deyi", "huaixiao"], en_words: &["smirk", "smug"] },
    EmojiSpec { emoji: "🤗", zh_words: &["抱抱", "拥抱", "安慰"], pinyins: &["baobao", "yongbao", "anwei"], en_words: &["hug", "hugs"] },
    EmojiSpec { emoji: "🥳", zh_words: &["庆祝", "派对", "生日", "恭喜"], pinyins: &["qingzhu", "paidui", "shengri", "gongxi"], en_words: &["party", "celebrate", "birthday"] },
    EmojiSpec { emoji: "🤯", zh_words: &["震撼", "炸裂", "崩溃", "离谱"], pinyins: &["zhenhan", "zhalie", "bengkui", "lipu"], en_words: &["mindblown", "boom", "insane"] },
    EmojiSpec { emoji: "🤒", zh_words: &["生病", "发烧", "感冒"], pinyins: &["shengbing", "fashao", "ganmao"], en_words: &["sick", "fever", "ill"] },
    EmojiSpec { emoji: "😷", zh_words: &["口罩", "生病", "感冒"], pinyins: &["kouzhao", "shengbing"], en_words: &["mask", "sick"] },
    EmojiSpec { emoji: "🤓", zh_words: &["学霸", "眼镜", "书呆子"], pinyins: &["xueba", "yanjing"], en_words: &["nerd", "geek", "study"] },
    EmojiSpec { emoji: "😈", zh_words: &["恶魔", "坏笑"], pinyins: &["emo", "huaixiao"], en_words: &["devil", "evil"] },
    EmojiSpec { emoji: "👻", zh_words: &["鬼", "幽灵", "万圣节"], pinyins: &["gui", "youling"], en_words: &["ghost", "halloween"] },
    EmojiSpec { emoji: "💀", zh_words: &["骷髅", "寄", "完了"], pinyins: &["kulou", "wanle"], en_words: &["skull", "dead"] },
    EmojiSpec { emoji: "🤖", zh_words: &["机器人", "AI", "人工智能"], pinyins: &["jiqiren", "ai"], en_words: &["robot", "bot", "ai"] },

    // Gestures & People
    EmojiSpec { emoji: "👍", zh_words: &["赞", "点赞", "棒", "好", "强", "厉害", "支持", "收到"], pinyins: &["zan", "dianzan", "bang", "qiang", "zhichi", "shoudao", "good", "emoji", "biaoqing"], en_words: &["thumbsup", "thumbs", "like", "good", "yes", "great", "nice", "emoji"] },
    EmojiSpec { emoji: "👎", zh_words: &["踩", "差评", "鄙视", "不行"], pinyins: &["cai", "chaping", "bishi", "buxing"], en_words: &["thumbsdown", "dislike", "bad", "no"] },
    EmojiSpec { emoji: "👌", zh_words: &["好的", "没问题", "可以", "行"], pinyins: &["ok", "haode", "meiwenti", "keyi"], en_words: &["ok", "okay", "sure", "perfect"] },
    EmojiSpec { emoji: "👏", zh_words: &["鼓掌", "拍手", "欢迎", "厉害", "恭喜"], pinyins: &["guzhang", "paishou", "huanying", "gongxi"], en_words: &["clap", "applause", "bravo"] },
    EmojiSpec { emoji: "🙏", zh_words: &["谢谢", "感谢", "拜托", "祈祷", "辛苦"], pinyins: &["xiexie", "ganxie", "baituo", "qidao", "xinku", "thx"], en_words: &["thanks", "thank", "please", "pray", "grateful"] },
    EmojiSpec { emoji: "🤝", zh_words: &["握手", "合作", "成交", "达成"], pinyins: &["woshou", "hezuo", "chengjiao"], en_words: &["handshake", "deal", "agree"] },
    EmojiSpec { emoji: "💪", zh_words: &["加油", "努力", "强壮", "健身", "冲"], pinyins: &["jiayou", "nuli", "qiangzhuang", "jianshen", "chong"], en_words: &["muscle", "strong", "gym", "fight", "power"] },
    EmojiSpec { emoji: "✌️", zh_words: &["胜利", "耶", "剪刀手", "和平"], pinyins: &["shengli", "ye", "heping"], en_words: &["peace", "victory", "yeah"] },
    EmojiSpec { emoji: "🤙", zh_words: &["六六六", "牛", "稳"], pinyins: &["liuliuliu", "666", "wen"], en_words: &["call", "shaka", "chill"] },
    EmojiSpec { emoji: "👋", zh_words: &["再见", "拜拜", "你好", "挥手"], pinyins: &["zaijian", "baibai", "nihao", "huishou"], en_words: &["wave", "hello", "hi", "bye", "goodbye"] },
    EmojiSpec { emoji: "🫶", zh_words: &["比心", "爱你", "感谢"], pinyins: &["bixin", "aini"], en_words: &["heart_hands", "love", "thanks"] },
    EmojiSpec { emoji: "👀", zh_words: &["看看", "围观", "注意", "眼睛"], pinyins: &["kankan", "weiguan", "yanjing"], en_words: &["eyes", "look", "watch", "see"] },

    // Hearts & Symbols
    EmojiSpec { emoji: "❤️", zh_words: &["爱心", "爱", "红心", "喜欢", "爱你", "心"], pinyins: &["aixin", "ai", "hongxin", "aini", "xin", "emoji", "biaoqing"], en_words: &["heart", "love", "red_heart", "emoji"] },
    EmojiSpec { emoji: "💔", zh_words: &["心碎", "失恋", "伤心"], pinyins: &["xinsui", "shilian"], en_words: &["broken_heart", "heartbreak"] },
    EmojiSpec { emoji: "✨", zh_words: &["闪亮", "星星", "漂亮", "精彩", "亮点"], pinyins: &["shanliang", "piaoliang", "liangdian", "xingxing"], en_words: &["sparkles", "shine", "magic", "clean"] },
    EmojiSpec { emoji: "🔥", zh_words: &["火", "热门", "爆", "加油", "厉害"], pinyins: &["huo", "remen", "bao", "emoji", "biaoqing"], en_words: &["fire", "hot", "lit", "flame", "emoji"] },
    EmojiSpec { emoji: "🎉", zh_words: &["庆祝", "恭喜", "撒花", "派对", "成功", "快乐"], pinyins: &["qingzhu", "gongxi", "sahua", "chenggong", "emoji", "biaoqing"], en_words: &["tada", "party", "congrats", "celebrate", "hooray", "emoji"] },
    EmojiSpec { emoji: "💯", zh_words: &["满分", "一百分", "完美", "绝对"], pinyins: &["manfen", "wanmei"], en_words: &["100", "hundred", "perfect"] },
    EmojiSpec { emoji: "✅", zh_words: &["完成", "对勾", "通过", "确认", "正确", "好了"], pinyins: &["wancheng", "duigou", "tongguo", "queren", "zhengque"], en_words: &["check", "done", "pass", "verified", "correct"] },
    EmojiSpec { emoji: "❌", zh_words: &["错误", "叉叉", "失败", "禁止", "取消"], pinyins: &["cuowu", "chacha", "shibai", "jinzhi", "quxiao"], en_words: &["cross", "wrong", "fail", "error", "cancel"] },
    EmojiSpec { emoji: "⚠️", zh_words: &["警告", "注意", "小心", "危险"], pinyins: &["jinggao", "zhuyi", "xiaoxin", "weixian"], en_words: &["warning", "warn", "caution", "alert"] },
    EmojiSpec { emoji: "❓", zh_words: &["问号", "疑问", "问题"], pinyins: &["wenhao", "wenti"], en_words: &["question", "what", "why"] },
    EmojiSpec { emoji: "❗", zh_words: &["感叹号", "重要", "紧急"], pinyins: &["gantanhao", "zhongyao", "jinji"], en_words: &["exclamation", "important", "urgent"] },
    EmojiSpec { emoji: "💡", zh_words: &["灵感", "主意", "想法", "灯泡", "提示"], pinyins: &["linggan", "zhuyi", "xiangfa", "dengpao", "tishi"], en_words: &["idea", "bulb", "tip", "hint"] },
    EmojiSpec { emoji: "⚡", zh_words: &["闪电", "快速", "速度", "电"], pinyins: &["shandian", "kuaisu", "sudu"], en_words: &["zap", "bolt", "lightning", "fast", "electric"] },
    EmojiSpec { emoji: "⭐", zh_words: &["星星", "收藏", "五星", "星"], pinyins: &["xingxing", "shoucang", "wuxing"], en_words: &["star", "favorite", "bookmark"] },

    // Nature & Weather
    EmojiSpec { emoji: "☀️", zh_words: &["太阳", "晴天", "阳光", "早上好", "早安"], pinyins: &["taiyang", "qingtian", "yangguang", "zaoan"], en_words: &["sun", "sunny", "morning", "bright"] },
    EmojiSpec { emoji: "🌙", zh_words: &["月亮", "晚安", "夜晚", "月"], pinyins: &["yueliang", "wanan", "yewan"], en_words: &["moon", "night", "goodnight"] },
    EmojiSpec { emoji: "🌧️", zh_words: &["下雨", "雨", "雨天"], pinyins: &["xiayu", "yu", "yutian"], en_words: &["rain", "rainy", "weather"] },
    EmojiSpec { emoji: "❄️", zh_words: &["雪", "下雪", "雪花", "冬天", "冷"], pinyins: &["xue", "xiaxue", "xuehua", "dongtian", "leng"], en_words: &["snow", "snowflake", "cold", "winter"] },
    EmojiSpec { emoji: "🌈", zh_words: &["彩虹", "美好"], pinyins: &["caihong"], en_words: &["rainbow"] },
    EmojiSpec { emoji: "🌊", zh_words: &["大海", "海浪", "海洋", "海"], pinyins: &["dahai", "hailang", "haiyang"], en_words: &["wave", "ocean", "sea"] },
    EmojiSpec { emoji: "🌸", zh_words: &["樱花", "花", "春天", "浪漫"], pinyins: &["yinghua", "hua", "chuntian"], en_words: &["sakura", "blossom", "spring", "flower"] },
    EmojiSpec { emoji: "🌹", zh_words: &["玫瑰", "鲜花", "花", "浪漫"], pinyins: &["meigui", "xianhua", "langman"], en_words: &["rose", "flower", "romance"] },
    EmojiSpec { emoji: "🌳", zh_words: &["树", "大树", "森林", "环保"], pinyins: &["shu", "dashu", "senlin"], en_words: &["tree", "forest", "nature"] },
    EmojiSpec { emoji: "⛰️", zh_words: &["山", "爬山", "高山"], pinyins: &["shan", "pashan"], en_words: &["mountain", "hike"] },

    // Animals
    EmojiSpec { emoji: "🐶", zh_words: &["狗", "小狗", "狗头", "汪"], pinyins: &["gou", "xiaogou", "goutou"], en_words: &["dog", "puppy", "doge"] },
    EmojiSpec { emoji: "🐱", zh_words: &["猫", "小猫", "猫咪", "喵"], pinyins: &["mao", "xiaomao", "maomi"], en_words: &["cat", "kitty", "meow"] },
    EmojiSpec { emoji: "🐼", zh_words: &["熊猫", "国宝"], pinyins: &["xiongmao"], en_words: &["panda"] },
    EmojiSpec { emoji: "🐰", zh_words: &["兔子", "兔"], pinyins: &["tuzi", "tu"], en_words: &["rabbit", "bunny"] },
    EmojiSpec { emoji: "🐷", zh_words: &["猪", "小猪", "猪头"], pinyins: &["zhu", "xiaozhu"], en_words: &["pig", "piggy"] },
    EmojiSpec { emoji: "🐮", zh_words: &["牛", "牛逼", "厉害"], pinyins: &["niu", "niubi"], en_words: &["cow", "bull"] },
    EmojiSpec { emoji: "🐉", zh_words: &["龙", "神龙"], pinyins: &["long"], en_words: &["dragon"] },
    EmojiSpec { emoji: "🐟", zh_words: &["鱼", "摸鱼", "咸鱼"], pinyins: &["yu", "moyu", "xianyu"], en_words: &["fish", "slack"] },
    EmojiSpec { emoji: "🦋", zh_words: &["蝴蝶"], pinyins: &["hudie"], en_words: &["butterfly"] },

    // Food & Drink
    EmojiSpec { emoji: "☕", zh_words: &["咖啡", "喝咖啡", "提神"], pinyins: &["kafei", "hekafei"], en_words: &["coffee", "cafe", "espresso"] },
    EmojiSpec { emoji: "🍵", zh_words: &["茶", "绿茶", "喝茶"], pinyins: &["cha", "lvcha", "hecha"], en_words: &["tea", "matcha"] },
    EmojiSpec { emoji: "🧋", zh_words: &["奶茶", "珍珠奶茶"], pinyins: &["naicha"], en_words: &["boba", "milk_tea"] },
    EmojiSpec { emoji: "🍺", zh_words: &["啤酒", "喝酒", "干杯"], pinyins: &["pijiu", "hejiu", "ganbei"], en_words: &["beer", "cheers", "drink"] },
    EmojiSpec { emoji: "🎂", zh_words: &["蛋糕", "生日", "生日快乐"], pinyins: &["dangao", "shengri", "shengrikuaile"], en_words: &["cake", "birthday"] },
    EmojiSpec { emoji: "🍉", zh_words: &["西瓜", "吃瓜"], pinyins: &["xigua", "chigua"], en_words: &["watermelon"] },
    EmojiSpec { emoji: "🍎", zh_words: &["苹果", "水果"], pinyins: &["pingguo", "shuiguo"], en_words: &["apple", "fruit"] },
    EmojiSpec { emoji: "🍓", zh_words: &["草莓"], pinyins: &["caomei"], en_words: &["strawberry"] },
    EmojiSpec { emoji: "🍚", zh_words: &["米饭", "吃饭", "干饭"], pinyins: &["mifan", "chifan", "ganfan"], en_words: &["rice", "meal", "dinner", "lunch"] },
    EmojiSpec { emoji: "🍜", zh_words: &["面条", "拉面", "吃面"], pinyins: &["miantiao", "lamian"], en_words: &["noodles", "ramen"] },
    EmojiSpec { emoji: "🍲", zh_words: &["火锅", "炖菜"], pinyins: &["huoguo"], en_words: &["hotpot", "stew"] },
    EmojiSpec { emoji: "🍕", zh_words: &["披萨", "比萨"], pinyins: &["pisa"], en_words: &["pizza"] },
    EmojiSpec { emoji: "🍔", zh_words: &["汉堡"], pinyins: &["hanbao"], en_words: &["burger", "hamburger"] },

    // Tech, Work, Study, Travel & Objects
    EmojiSpec { emoji: "🚀", zh_words: &["火箭", "起飞", "发布", "上线", "冲"], pinyins: &["huojian", "qifei", "fabu", "shangxian"], en_words: &["rocket", "launch", "ship", "deploy", "fast"] },
    EmojiSpec { emoji: "✈️", zh_words: &["飞机", "出差", "旅行", "旅游", "航班"], pinyins: &["feiji", "chuchai", "lvxing", "lvyou"], en_words: &["plane", "airplane", "flight", "travel"] },
    EmojiSpec { emoji: "🚗", zh_words: &["汽车", "开车", "车"], pinyins: &["qiche", "kaiche"], en_words: &["car", "drive"] },
    EmojiSpec { emoji: "💻", zh_words: &["电脑", "编程", "代码", "开发", "办公", "工作"], pinyins: &["diannao", "biancheng", "daima", "kaifa", "bangong"], en_words: &["laptop", "computer", "code", "coding", "dev", "work"] },
    EmojiSpec { emoji: "📱", zh_words: &["手机", "电话"], pinyins: &["shouji", "dianhua"], en_words: &["phone", "mobile", "iphone"] },
    EmojiSpec { emoji: "📚", zh_words: &["学习", "读书", "书", "复习", "知识"], pinyins: &["xuexi", "dushu", "fuxi", "zhishi"], en_words: &["book", "books", "study", "learn", "read"] },
    EmojiSpec { emoji: "✏️", zh_words: &["写", "笔记", "铅笔", "编辑"], pinyins: &["biji", "qianbi", "bianji"], en_words: &["pencil", "write", "edit", "note"] },
    EmojiSpec { emoji: "🎓", zh_words: &["毕业", "学位", "大学", "考试"], pinyins: &["biye", "xuewei", "kaoshi"], en_words: &["graduate", "graduation", "university", "exam"] },
    EmojiSpec { emoji: "💼", zh_words: &["工作", "上班", "职场", "公文包"], pinyins: &["gongzuo", "shangban"], en_words: &["work", "job", "office", "briefcase"] },
    EmojiSpec { emoji: "💰", zh_words: &["钱", "发财", "工资", "奖金", "有钱"], pinyins: &["qian", "facai", "gongzi", "jiangjin"], en_words: &["money", "cash", "rich", "salary", "pay"] },
    EmojiSpec { emoji: "🧧", zh_words: &["红包", "过年", "新年"], pinyins: &["hongbao", "guonian", "xinnian"], en_words: &["red_envelope", "hongbao"] },
    EmojiSpec { emoji: "🎁", zh_words: &["礼物", "惊喜", "送礼"], pinyins: &["liwu", "jingxi"], en_words: &["gift", "present", "surprise"] },
    EmojiSpec { emoji: "🎵", zh_words: &["音乐", "唱歌", "听歌", "歌"], pinyins: &["yinyue", "changge", "tingge"], en_words: &["music", "song", "sing"] },
    EmojiSpec { emoji: "⏰", zh_words: &["时间", "闹钟", "提醒", "准时", "小时"], pinyins: &["shijian", "naozhong", "tixing", "zhunshi"], en_words: &["clock", "alarm", "time", "reminder", "deadline"] },
    EmojiSpec { emoji: "📧", zh_words: &["邮件", "邮箱", "发邮件"], pinyins: &["youjian", "youxiang"], en_words: &["mail", "email", "inbox"] },
    EmojiSpec { emoji: "🔒", zh_words: &["锁", "加密", "安全", "隐私", "离线"], pinyins: &["suo", "jiami", "anquan", "yinsi"], en_words: &["lock", "secure", "security", "private"] },
    EmojiSpec { emoji: "🔑", zh_words: &["钥匙", "密钥", "关键", "密码"], pinyins: &["yaoshi", "miyao", "guanjian", "mima"], en_words: &["key", "password", "secret"] },
    EmojiSpec { emoji: "🐛", zh_words: &["虫子", "漏洞", "故障"], pinyins: &["bug", "chongzi", "loudong"], en_words: &["bug", "debug", "issue"] },
    EmojiSpec { emoji: "🛠️", zh_words: &["工具", "修复", "维修", "设置"], pinyins: &["gongju", "xiufu", "weixiu"], en_words: &["tools", "fix", "build", "wrench"] },
    EmojiSpec { emoji: "📦", zh_words: &["打包", "快递", "包裹", "安装包"], pinyins: &["dabao", "kuaidi", "baoguo"], en_words: &["package", "box", "ship", "release"] },
    EmojiSpec { emoji: "🌍", zh_words: &["世界", "地球", "全球", "国际"], pinyins: &["shijie", "diqiu", "quanqiu", "guoji"], en_words: &["world", "earth", "globe", "global"] },
];

#[derive(Debug, Clone)]
pub struct EmojiLexicon {
    by_pinyin: HashMap<&'static str, Vec<&'static str>>,
    by_zh_word: HashMap<&'static str, Vec<&'static str>>,
    by_en_word: HashMap<&'static str, Vec<&'static str>>,
}

impl Default for EmojiLexicon {
    fn default() -> Self {
        Self::new()
    }
}

impl EmojiLexicon {
    pub fn new() -> Self {
        let mut by_pinyin: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
        let mut by_zh_word: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
        let mut by_en_word: HashMap<&'static str, Vec<&'static str>> = HashMap::new();

        for spec in EMOJI_TABLE {
            for &py in spec.pinyins {
                let list = by_pinyin.entry(py).or_default();
                if !list.contains(&spec.emoji) {
                    list.push(spec.emoji);
                }
            }
            for &zw in spec.zh_words {
                let list = by_zh_word.entry(zw).or_default();
                if !list.contains(&spec.emoji) {
                    list.push(spec.emoji);
                }
            }
            for &ew in spec.en_words {
                let list = by_en_word.entry(ew).or_default();
                if !list.contains(&spec.emoji) {
                    list.push(spec.emoji);
                }
            }
        }

        Self {
            by_pinyin,
            by_zh_word,
            by_en_word,
        }
    }

    /// Look up emojis matching either the typed Pinyin key or the top Chinese candidate word
    /// (works across Full Pinyin, Jianpin, and all 5 Shuangpin schemes automatically!).
    pub fn lookup_chinese(&self, joined_pinyin: &str, top_zh_word: Option<&str>, limit: usize) -> Vec<&'static str> {
        let mut out = Vec::new();
        if let Some(word) = top_zh_word {
            if let Some(list) = self.by_zh_word.get(word) {
                for &e in list {
                    if !out.contains(&e) {
                        out.push(e);
                        if out.len() >= limit {
                            return out;
                        }
                    }
                }
            }
        }
        if let Some(list) = self.by_pinyin.get(joined_pinyin) {
            for &e in list {
                if !out.contains(&e) {
                    out.push(e);
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }

    /// Look up emojis by English keyword (exact or prefix when triggered via `:keyword`).
    pub fn lookup_english(&self, query: &str, allow_prefix: bool, limit: usize) -> Vec<&'static str> {
        let key = query.trim().trim_start_matches(':').to_ascii_lowercase();
        if key.is_empty() {
            if allow_prefix {
                return vec!["😄", "😂", "❤️", "👍", "🔥", "🎉", "🤔", "🚀"]
                    .into_iter()
                    .take(limit)
                    .collect();
            }
            return Vec::new();
        }
        let mut out = Vec::new();
        if let Some(list) = self.by_en_word.get(key.as_str()) {
            for &e in list {
                if !out.contains(&e) {
                    out.push(e);
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        if allow_prefix && key.len() >= 2 && out.len() < limit {
            for spec in EMOJI_TABLE {
                if spec.en_words.iter().any(|w| w.starts_with(key.as_str()))
                    && !out.contains(&spec.emoji)
                {
                    out.push(spec.emoji);
                    if out.len() >= limit {
                        break;
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_chinese_pinyin_words_and_english_emojis() {
        let lex = EmojiLexicon::new();
        assert!(lex.lookup_chinese("kaixin", Some("开心"), 4).contains(&"😄"));
        assert!(lex.lookup_chinese("kafw", Some("咖啡"), 4).contains(&"☕"));
        assert!(lex.lookup_chinese("emoji", None, 6).len() >= 4);
        assert!(lex.lookup_english("rocket", false, 3).contains(&"🚀"));
        assert!(lex.lookup_english(":fir", true, 3).contains(&"🔥"));
    }
}
