//! 얼굴 표정: 지금 하는 일과 방금 한 말에 맞춰 표정을 고른다.
//!
//! 주인공 모델에는 표정마다 얼굴 그림(눈·눈썹·입·볼터치)이 한 벌씩 들어 있다 (`expr_<표정>_...`).
//! 그릴 때 지금 표정의 그림만 그린다.

use crate::skeleton::{Blend, BodyDynamics};

/// 표정 (모델의 `expr_<이름>`과 같은 이름)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Expression {
    #[default]
    Neutral,
    Smile,
    Laugh,
    Surprised,
    /// 화남 (힘쓸 때 이를 악문 얼굴로도 쓴다)
    Angry,
    Sad,
    Shy,
    Wink,
    Sleepy,
}

impl Expression {
    pub const ALL: [Expression; 9] = [
        Expression::Neutral,
        Expression::Smile,
        Expression::Laugh,
        Expression::Surprised,
        Expression::Angry,
        Expression::Sad,
        Expression::Shy,
        Expression::Wink,
        Expression::Sleepy,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Expression::Neutral => "neutral",
            Expression::Smile => "smile",
            Expression::Laugh => "laugh",
            Expression::Surprised => "surprised",
            Expression::Angry => "angry",
            Expression::Sad => "sad",
            Expression::Shy => "shy",
            Expression::Wink => "wink",
            Expression::Sleepy => "sleepy",
        }
    }

    /// 조각 이름의 `expr_<이름>_`에서 표정을 읽는다
    pub fn from_part_name(name: &str) -> Option<Expression> {
        let rest = &name[name.find("expr_")? + 5..];
        let word = rest.split('_').next()?;
        Expression::ALL.into_iter().find(|e| e.name() == word)
    }

    /// 채팅 한 줄에 담긴 감정 (없으면 None). 앞에 있는 규칙이 먼저다
    pub fn from_chat(text: &str) -> Option<Expression> {
        let t = text.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
        if has(&["ㅠ", "ㅜ", "슬퍼", "슬프", "속상", "미안", "😢", "😭", ":("]) {
            Some(Expression::Sad)
        } else if has(&["화나", "화났", "짜증", "열받", "😠", "😡", ">:("]) {
            Some(Expression::Angry)
        } else if has(&["졸려", "졸리", "피곤", "잘자", "zz", "😴"]) {
            Some(Expression::Sleepy)
        } else if has(&["부끄", "쑥스", "헤헤", "//", "😳", "☺"]) {
            Some(Expression::Shy)
        } else if has(&[";)", "😉", "찡긋", "윙크"]) {
            Some(Expression::Wink)
        } else if has(&["ㅋ", "ㅎㅎ", "하하", "lol", "😂", "😆", "xd"]) {
            Some(Expression::Laugh)
        } else if has(&["헉", "깜짝", "대박", "어?", "엥", "?!", "!?", "😮", "😲"]) {
            Some(Expression::Surprised)
        } else if has(&[
            "^^", ":)", "😊", "🙂", "좋아", "고마", "감사", "안녕", "반가", "축하",
        ]) {
            Some(Expression::Smile)
        } else {
            None
        }
    }
}

/// 말하고 나서 그 감정이 얼굴에 남는 시간 (초)
pub const CHAT_FACE_SECS: f32 = 4.0;
/// 이만큼 앉아 있으면 졸린다 (초)
const DOZE_SECS: f32 = 25.0;
/// 표정이 바뀌면 적어도 이만큼은 유지한다 (깜빡이듯 바뀌지 않게)
const HOLD_SECS: f32 = 0.35;
/// 이보다 빨리 떨어지면 놀란다 (m/s)
const SCARY_FALL: f32 = 9.0;

/// 표정을 고르는 데 쓰는 지금 상태
#[derive(Debug, Clone, Copy, Default)]
pub struct Situation {
    pub vertical_speed: f32,
    pub on_ground: bool,
    pub ground_speed: f32,
    pub climbing: bool,
    /// 방금 한 말의 감정 (말한 지 CHAT_FACE_SECS 안)
    pub chat: Option<Expression>,
}

/// 캐릭터의 표정 상태
#[derive(Debug, Clone, Copy, Default)]
pub struct Mood {
    pub current: Expression,
    /// 지금 표정을 유지한 시간
    held: f32,
    /// 계속 앉아 있던 시간
    sitting: f32,
}

impl Mood {
    pub fn step(&mut self, s: &Situation, blend: &Blend, body: &BodyDynamics, dt: f32) {
        self.sitting = if blend.resting() > 0.5 {
            self.sitting + dt
        } else {
            0.0
        };
        let want = self.want(s, blend, body);
        self.held += dt;
        if want != self.current && self.held >= HOLD_SECS {
            self.current = want;
            self.held = 0.0;
        }
    }

    fn want(&self, s: &Situation, blend: &Blend, body: &BodyDynamics) -> Expression {
        // 몸이 먼저: 높은 데서 떨어지거나 구르면 놀라고, 벽에 매달리면 힘을 준다
        if body.roll > 0.0 || (!s.on_ground && !s.climbing && s.vertical_speed < -SCARY_FALL) {
            return Expression::Surprised;
        }
        if s.climbing {
            return Expression::Angry;
        }
        if let Some(e) = s.chat {
            return e;
        }
        if let Some((e, _)) = blend.emote_now.filter(|_| blend.emote > 0.4) {
            use terrive_shared::components::Emote;
            return match e {
                Emote::Sad => Expression::Sad,
                Emote::Heart => Expression::Wink,
                Emote::Cheer | Emote::Laugh | Emote::StepDance | Emote::SwayDance => {
                    Expression::Laugh
                }
                Emote::HandsUp => Expression::Surprised,
                Emote::Bow | Emote::ThumbsUp | Emote::Point | Emote::Stretch => Expression::Smile,
                Emote::Salute | Emote::CrossArms | Emote::Think => Expression::Neutral,
            };
        }
        if blend.wave + blend.clap + blend.dance > 0.4 {
            return Expression::Laugh;
        }
        if blend.resting() > 0.5 {
            return if self.sitting > DOZE_SECS {
                Expression::Sleepy
            } else {
                Expression::Smile
            };
        }
        // 신나게 달릴 때는 웃는다
        if s.on_ground && s.ground_speed > 5.0 {
            return Expression::Smile;
        }
        Expression::Neutral
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_part_names() {
        assert_eq!(
            Expression::from_part_name("head__expr_sad_eye_blink_noline_0"),
            Some(Expression::Sad)
        );
        assert_eq!(
            Expression::from_part_name("head__expr_laugh_mouth_noline_bend_x_1"),
            Some(Expression::Laugh)
        );
        assert_eq!(Expression::from_part_name("head__mat_skin_0"), None);
    }

    #[test]
    fn chat_feelings() {
        assert_eq!(
            Expression::from_chat("ㅋㅋㅋ 웃겨"),
            Some(Expression::Laugh)
        );
        assert_eq!(
            Expression::from_chat("오늘 너무 슬퍼ㅠㅠ"),
            Some(Expression::Sad)
        );
        assert_eq!(
            Expression::from_chat("안녕하세요!"),
            Some(Expression::Smile)
        );
        assert_eq!(
            Expression::from_chat("헉 진짜?"),
            Some(Expression::Surprised)
        );
        assert_eq!(Expression::from_chat("12시에 광장에서 만나요"), None);
    }

    #[test]
    fn face_follows_what_the_body_does() {
        let body = BodyDynamics::default();
        let mut mood = Mood::default();
        let calm = Situation {
            on_ground: true,
            ..Default::default()
        };
        let run = |mood: &mut Mood, s: &Situation, blend: &Blend, secs: f32| {
            for _ in 0..(secs * 60.0) as usize {
                mood.step(s, blend, &body, 1.0 / 60.0);
            }
            mood.current
        };
        assert_eq!(
            run(&mut mood, &calm, &Blend::default(), 1.0),
            Expression::Neutral
        );
        let waving = Blend {
            wave: 1.0,
            ..Default::default()
        };
        assert_eq!(run(&mut mood, &calm, &waving, 1.0), Expression::Laugh);
        let falling = Situation {
            vertical_speed: -15.0,
            ..Default::default()
        };
        assert_eq!(
            run(&mut mood, &falling, &Blend::default(), 1.0),
            Expression::Surprised
        );
        let sitting = Blend {
            sit: 1.0,
            ..Default::default()
        };
        assert_eq!(run(&mut mood, &calm, &sitting, 2.0), Expression::Smile);
        assert_eq!(run(&mut mood, &calm, &sitting, 30.0), Expression::Sleepy);
        // 말하면 앉아 있어도 말의 감정이 먼저
        let said = Situation {
            chat: Some(Expression::Sad),
            ..calm
        };
        assert_eq!(run(&mut mood, &said, &sitting, 1.0), Expression::Sad);
    }

    #[test]
    fn face_does_not_flicker() {
        let body = BodyDynamics::default();
        let mut mood = Mood::default();
        let waving = Blend {
            wave: 1.0,
            ..Default::default()
        };
        let s = Situation {
            on_ground: true,
            ..Default::default()
        };
        // 한 프레임만 손을 흔들어도 바로 바뀌지 않는다 (처음 HOLD_SECS 동안)
        mood.step(&s, &waving, &body, 0.1);
        mood.step(&s, &Blend::default(), &body, 0.1);
        assert_eq!(mood.current, Expression::Neutral);
    }
}
