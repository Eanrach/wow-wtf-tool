//! Offline runtime localization for the desktop GUI.
//! `src/i18n_data.rs` is generated from `locales/*.json` by tools/localize.py;
//! the shipped executable embeds all translations and performs no network I/O.
use crate::i18n_data::ENTRIES;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang { ZhCn, ZhTw, En, Ru, De, Fr, Ja, Ko }

impl Lang {
    pub const ALL: [Lang; 8] = [Lang::ZhCn,Lang::ZhTw,Lang::En,Lang::Ru,Lang::De,Lang::Fr,Lang::Ja,Lang::Ko];
    pub fn code(self)->&'static str { match self {Lang::ZhCn=>"zh-CN",Lang::ZhTw=>"zh-TW",Lang::En=>"en",Lang::Ru=>"ru",Lang::De=>"de",Lang::Fr=>"fr",Lang::Ja=>"ja",Lang::Ko=>"ko"} }
    pub fn native_name(self)->&'static str { match self {Lang::ZhCn=>"简体中文",Lang::ZhTw=>"繁體中文",Lang::En=>"English",Lang::Ru=>"Русский",Lang::De=>"Deutsch",Lang::Fr=>"Français",Lang::Ja=>"日本語",Lang::Ko=>"한국어"} }
    fn data_index(self)->Option<usize> { match self {Lang::ZhCn=>None,other=>Some(Lang::ALL.iter().position(|x|x==&other).unwrap()-1)} }
}

thread_local! { static CURRENT: Cell<Lang> = const { Cell::new(Lang::ZhCn) }; }

pub fn set_language(lang:Lang){ CURRENT.with(|c|c.set(lang)); }
pub fn language()->Lang{ CURRENT.with(|c|c.get()) }

fn table()->&'static HashMap<&'static str,[&'static str;7]> {
    static TABLE:OnceLock<HashMap<&'static str,[&'static str;7]>>=OnceLock::new();
    TABLE.get_or_init(||ENTRIES.iter().copied().collect())
}

/// Translate a static Simplified-Chinese UI literal into the active language.
/// Simplified Chinese is the source language and is returned unchanged.
pub fn tr(zh:&'static str)->&'static str{
    let Some(index)=language().data_index() else{return zh;};
    table().get(zh).map(|row|row[index]).unwrap_or(zh)
}

/// Translate a dynamic backend value (status/evidence/kind) when a translation
/// exists; otherwise return the original text. Used at display boundaries only.
pub fn trd(s:&str)->String{
    if language()==Lang::ZhCn{return s.to_string();}
    table().get(s).map(|row|row[language().data_index().unwrap()].to_string()).unwrap_or_else(||s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_native_language_has_no_missing_static_translation(){
        set_language(Lang::ZhCn);
        let original=tr("备份与恢复");
        assert_eq!(original,"备份与恢复");
        for lang in Lang::ALL.into_iter().skip(1){
            set_language(lang);
            let v=tr("备份与恢复");
            assert!(!v.is_empty(),"empty translation for {:?}",lang);
            assert!(v!=original,"{:?} should be localized, got source text",lang);
        }
        set_language(Lang::ZhCn);
    }
}
