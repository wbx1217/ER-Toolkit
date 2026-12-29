use er_protocol::{FeatureId, ids};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeatureCategory {
    Combat,
    Stats,
    World,
    Travel,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ControlKind {
    Toggle,
    Slider {
        min: f32,
        max: f32,
        step: f32,
        unit: &'static str,
    },
    Counter,
}

#[derive(Debug, Clone)]
pub struct FeatureSpec {
    pub id: FeatureId,
    pub category: FeatureCategory,
    pub title: &'static str,
    pub keywords: &'static str,
    pub control: ControlKind,
    pub persistent: bool,
}

pub struct FeatureRegistry {
    features: Vec<FeatureSpec>,
}

impl Default for FeatureRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl FeatureRegistry {
    pub fn new() -> Self {
        let features = vec![
            // Combat & survival (temporary)
            FeatureSpec {
                id: ids::GOD_MODE,
                category: FeatureCategory::Combat,
                title: "无敌模式",
                keywords: "wudi god budie 不死 锁血",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::INF_HP,
                category: FeatureCategory::Combat,
                title: "无限生命",
                keywords: "wuxian hp shengming 血量 回血",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::INF_FP,
                category: FeatureCategory::Combat,
                title: "无限专注",
                keywords: "wuxian fp zhuanzhu 蓝量 魔法",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::INF_STAMINA,
                category: FeatureCategory::Combat,
                title: "无限精力",
                keywords: "wuxian sp jingli naili 耐力 体力",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::INF_GOODS,
                category: FeatureCategory::Combat,
                title: "无限消耗品",
                keywords: "wuxian wupin xiaohao 道具 圣杯瓶 喝药",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::INF_ARROWS,
                category: FeatureCategory::Combat,
                title: "无限箭矢",
                keywords: "wuxian jianshi gongjian 弩箭",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::ONE_HIT_KILL,
                category: FeatureCategory::Combat,
                title: "一击必杀",
                keywords: "yiji bisha miaosha 秒杀 超级伤害",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::HORSE_NO_DEAD,
                category: FeatureCategory::Combat,
                title: "灵马无敌",
                keywords: "lingma ma horse 托雷特 无限血",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::DISABLE_ENEMY_AI,
                category: FeatureCategory::Combat,
                title: "禁用敌人 AI",
                keywords: "diren ai dongjie tingzhi 站桩 发呆 冻结 停止攻击",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::IMMUNE_STATUS,
                category: FeatureCategory::Combat,
                title: "免疫异常状态",
                keywords: "mianyi yichang 中毒 猩红腐败 出血 冻伤 催眠 发狂 咒死",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::NO_RUNE_LOSS,
                category: FeatureCategory::Combat,
                title: "死亡不掉卢恩",
                keywords: "siwang budiao luen rune arc 大卢恩 弯弧 保护",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::OUTGOING_DAMAGE_MULT,
                category: FeatureCategory::Combat,
                title: "伤害倍率",
                keywords: "shanghai beilv gongji damage 增伤 倍率 输出",
                control: ControlKind::Slider {
                    min: 1.0,
                    max: 10.0,
                    step: 1.0,
                    unit: "x",
                },
                persistent: false,
            },
            FeatureSpec {
                id: ids::INCOMING_DAMAGE_MULT,
                category: FeatureCategory::Combat,
                title: "受伤倍率",
                keywords: "shoushang beilv jianshang defense 减伤 承伤",
                control: ControlKind::Slider {
                    min: 0.0,
                    max: 1.0,
                    step: 0.1,
                    unit: "x",
                },
                persistent: false,
            },
            // Stats & DLC blessings (persistent)
            FeatureSpec {
                id: ids::RUNES,
                category: FeatureCategory::Stats,
                title: "编辑卢恩",
                keywords: "luen runes 魂 钱",
                control: ControlKind::Counter,
                persistent: true,
            },
            FeatureSpec {
                id: ids::SCADUTREE_BLESSING,
                category: FeatureCategory::Stats,
                title: "幽影树庇佑",
                keywords: "youyingshu dlc biyou 庇佑",
                control: ControlKind::Counter,
                persistent: true,
            },
            FeatureSpec {
                id: ids::SPIRIT_ASH_BLESSING,
                category: FeatureCategory::Stats,
                title: "灵灰庇佑",
                keywords: "linghui dlc biyou 骨灰 灵马",
                control: ControlKind::Counter,
                persistent: true,
            },
            // World & movement
            FeatureSpec {
                id: ids::PLAYER_SPEED,
                category: FeatureCategory::World,
                title: "移动速度",
                keywords: "yisu sudu benpao 跑图 加速 变速",
                control: ControlKind::Slider {
                    min: 0.5,
                    max: 4.0,
                    step: 0.5,
                    unit: "x",
                },
                persistent: false,
            },
            FeatureSpec {
                id: ids::FREEZE_TIME,
                category: FeatureCategory::World,
                title: "锁定时间",
                keywords: "shijian time dongjie 白天 夜晚",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::SHOW_ALL_MAPS,
                category: FeatureCategory::Travel,
                title: "临时解锁全地图",
                keywords: "ditu map quanbu 地图 迷雾 临时",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::SHOW_ALL_GRACES,
                category: FeatureCategory::Travel,
                title: "临时解锁全赐福",
                keywords: "cifu grace chuansong 赐福 篝火 临时",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::FORCE_FAST_TRAVEL,
                category: FeatureCategory::Travel,
                title: "随时快速传送",
                keywords: "suishi kuaisu chuansong zhandou 战斗中 地牢 禁传",
                control: ControlKind::Toggle,
                persistent: false,
            },
            // Special effects & buffs (player-scoped, temporary)
            FeatureSpec {
                id: ids::LIGHT_MODE,
                category: FeatureCategory::World,
                title: "随身照明",
                keywords: "xingguang tideng zhaomingshi light 星光 提灯 照明石 照明",
                control: ControlKind::Counter,
                persistent: false,
            },
            FeatureSpec {
                id: ids::SENTRY_TORCH_REVEAL,
                category: FeatureCategory::World,
                title: "哨兵火把显隐",
                keywords: "shaobing huoba xianyin yinshen heidao 哨兵火把 隐身 黑刀",
                control: ControlKind::Toggle,
                persistent: false,
            },
            FeatureSpec {
                id: ids::BUFF_DURATION_MULT,
                category: FeatureCategory::World,
                title: "附魔时长",
                keywords: "fumo buff shichang yongjiu 永久 武器附魔 油脂",
                control: ControlKind::Slider {
                    min: 0.0,
                    max: 10.0,
                    step: 1.0,
                    unit: "x",
                },
                persistent: false,
            },
        ];
        Self { features }
    }

    pub fn all(&self) -> &[FeatureSpec] {
        &self.features
    }

    pub fn get(&self, id: FeatureId) -> Option<&FeatureSpec> {
        self.features.iter().find(|f| f.id == id)
    }

    pub fn by_category(&self, category: FeatureCategory) -> Vec<&FeatureSpec> {
        self.features
            .iter()
            .filter(|f| f.category == category)
            .collect()
    }

    pub fn search(&self, query: &str) -> Vec<&FeatureSpec> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.features.iter().collect();
        }
        self.features
            .iter()
            .filter(|f| {
                f.title.to_lowercase().contains(&q) || f.keywords.to_lowercase().contains(&q)
            })
            .collect()
    }
}
