//! 结果组装 / 文件模式 / 直接路径 / 查询日志闸门回归。

use super::super::test_support::{settings_result, test_state};
use super::{
    build_direct_path_results, build_empty_query_lists, is_current_file_response,
    prepend_direct_path_results,
};
use crate::file_search::FileFilter;
use crate::model::ResultAction;
use crate::ui::actions::menu_action;
use crate::ui::MenuAction;

#[test]
fn editing_query_does_not_refocus_the_text_input() {
    use crate::ui::interaction::update;
    use crate::ui::Message;

    let _guard = crate::ui::backend::PENDING_FULL_TEST_LOCK.lock().unwrap();
    for files_mode in [false, true] {
        let mut state = test_state("MuMu助手");
        state.files_mode = files_mode;
        state.query_log = false;
        // 控件已维护插入后的光标；重复 focus 会将光标移到末尾。
        let task = update(&mut state, Message::QueryChanged("MuMu挂机助手".into()));
        assert_eq!(state.query, "MuMu挂机助手");
        assert_eq!(task.units(), 1, "输入变化只应发出结果滚动操作");
    }
}

#[test]
fn pinned_file_moves_to_front_and_unpin_restores_order() {
    use crate::model::{AppItem, SearchResult};
    use crate::ui::actions::menu_entries;

    let mut state = test_state("MuMu");
    state.files_mode = true;
    state.query_log = false;
    state.history =
        Some(crate::storage::HistoryDb::open(std::path::Path::new(":memory:")).unwrap());
    let files: Vec<_> = (0..3)
        .map(|i| {
            SearchResult::scored(
                AppItem::scanned(
                    format!("file:{i}"),
                    "MuMu挂机助手.exe".into(),
                    format!(r"D:\Copies\{i}\MuMu挂机助手.exe"),
                    None,
                    None,
                    "file-search",
                ),
                400,
                "file",
            )
        })
        .collect();
    state.file_results = files.clone();
    let item = files[2].item.clone();
    let _ = menu_action(&mut state, item.clone(), MenuAction::TogglePin);
    state.apply_app_search_ready(state.app_query_generation, "MuMu".into(), vec![], 0, 0);
    assert_eq!(
        state.results[0].item.id, item.id,
        "第三条置顶后必须成为第一条"
    );
    assert!(menu_entries(&state, &item)
        .iter()
        .any(|(label, action)| label == "取消置顶" && *action == MenuAction::TogglePin));

    // 同代际后台刷新也必须保留置顶顺序。
    state.apply_app_search_ready(state.app_query_generation, "MuMu".into(), vec![], 0, 0);
    assert_eq!(state.results[0].item.id, item.id);
    let _ = menu_action(&mut state, item.clone(), MenuAction::TogglePin);
    state.apply_app_search_ready(state.app_query_generation, "MuMu".into(), vec![], 0, 0);
    assert_eq!(
        state.results.iter().map(|r| &r.item.id).collect::<Vec<_>>(),
        files.iter().map(|r| &r.item.id).collect::<Vec<_>>()
    );
    assert!(menu_entries(&state, &item)
        .iter()
        .any(|(label, action)| label == "置顶" && *action == MenuAction::TogglePin));
}

#[test]
fn pinned_app_survives_file_merge_truncation() {
    use crate::model::{AppItem, SearchResult};

    let mut state = test_state("MuMu");
    state.files_mode = true;
    state.query_log = false;
    state.file_results = (0..crate::search::MAX_RESULTS)
        .map(|i| {
            SearchResult::scored(
                AppItem::scanned(
                    format!("file:{i}"),
                    format!("MuMu-{i}.txt"),
                    format!(r"D:\Files\MuMu-{i}.txt"),
                    None,
                    None,
                    "file-search",
                ),
                400,
                "file",
            )
        })
        .collect();
    let mut app = settings_result();
    app.item.id = "app:mumu".into();
    state.pinned.insert(app.item.id.clone());

    state.apply_app_search_ready(0, "MuMu".into(), vec![app], 0, 0);

    assert_eq!(state.results.len(), crate::search::MAX_RESULTS);
    assert_eq!(state.results[0].item.id, "app:mumu");
    assert_eq!(state.results[1].item.id, "file:0", "普通命中保留原有顺序");
}

fn test_history(tag: &str) -> crate::storage::HistoryDb {
    let path = std::env::temp_dir().join(format!(
        "kite-results-{tag}-{}-{}.db",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    crate::storage::HistoryDb::open(&path).unwrap()
}

fn grok_full_index() -> crate::model::AppIndex {
    use crate::model::{AppIndex, AppItem};

    let mut grok = AppItem::scanned(
        "grok-cli".into(),
        "grok".into(),
        r"C:\Users\example\.grok\bin\grok.exe".into(),
        None,
        None,
        "commands",
    );
    grok.attach_search_fields();
    let mut full = AppIndex {
        apps: vec![grok],
        system_entries: Vec::new(),
        retrieval: None,
    };
    full.rebuild_retrieval();
    full
}

#[test]
fn visible_query_adopts_completed_full_index_before_search() {
    use crate::ui::backend::{queue_pending_full_for_test, PENDING_FULL_TEST_LOCK};
    use crate::ui::interaction::update;
    use crate::ui::Message;

    let _guard = PENDING_FULL_TEST_LOCK.lock().unwrap();
    let mut state = test_state("");
    state.index.lock().unwrap().rebuild_retrieval();
    queue_pending_full_for_test(grok_full_index());

    let _ = update(&mut state, Message::FullIndexReady(1));
    let _ = update(&mut state, Message::QueryChanged("grok".into()));

    let index = state.index.lock().unwrap();
    assert!(index.apps.iter().any(|item| item.name == "grok"));
    assert_eq!(state.index_generation, 1);
    assert_eq!(state.query, "grok");
    assert_eq!(state.app_query_generation, 1);
}

#[test]
fn active_query_refreshes_when_full_index_finishes() {
    use crate::ui::backend::{queue_pending_full_for_test, PENDING_FULL_TEST_LOCK};
    use crate::ui::interaction::update;
    use crate::ui::Message;

    let _guard = PENDING_FULL_TEST_LOCK.lock().unwrap();
    let mut state = test_state("grok");
    state.index.lock().unwrap().rebuild_retrieval();
    state.refresh_results();
    let old_query_generation = state.app_query_generation;
    queue_pending_full_for_test(grok_full_index());

    let _ = update(&mut state, Message::FullIndexReady(1));

    let index = state.index.lock().unwrap();
    assert!(index.apps.iter().any(|item| item.name == "grok"));
    assert_eq!(state.index_generation, 1);
    assert!(state.app_query_generation > old_query_generation);
}

#[test]
fn bootstrap_ready_bumps_index_generation_and_clears_base_cache() {
    use super::super::interaction::update;
    use super::super::Message;

    let mut state = test_state("chrome");
    {
        let mut item = crate::model::AppItem::scanned(
            "chrome".into(),
            "Google Chrome".into(),
            r"C:\Program Files\Google\Chrome\Application\chrome.exe".into(),
            None,
            None,
            "start-menu",
        );
        item.attach_search_fields();
        let mut index = state.index.lock().unwrap_or_else(|e| e.into_inner());
        index.apps.push(item);
        index.rebuild_retrieval();
    }
    let before_gen = state.index_generation;
    let epoch = state.base_hit_cache.epoch();
    assert!(state
        .base_hit_cache
        .insert_if_epoch(epoch, before_gen, "chrome", vec![]));
    assert!(!state.base_hit_cache.is_empty());
    state.index_ready = false;

    let _ = update(&mut state, Message::BootstrapReady(1));

    assert!(
        state.index_generation == before_gen.wrapping_add(1),
        "Bootstrap 必须提升索引代际"
    );
    assert!(
        state.base_hit_cache.is_empty(),
        "Bootstrap 后不得继续服务旧代际候选缓存"
    );
    assert!(state.index_ready);
}

#[test]
fn non_empty_query_refresh_delegates_to_worker() {
    let mut state = test_state("k");
    let before = state.app_search_worker.latest_seq();

    state.refresh_results();

    assert!(
        state.app_search_worker.latest_seq() > before,
        "非空 Query 必须交给常驻 worker 组装，而不是同步内联一份"
    );
    assert_eq!(state.app_query_generation, 1);
    // 同步调用不再改写列表：结果只由 AppSearchReady 落地。
    assert_eq!(state.results.len(), 1);
    assert_eq!(state.results[0].item.id, "kite:settings");
}

#[test]
fn empty_query_refresh_stays_synchronous() {
    let mut state = test_state("");

    state.refresh_results();

    assert!(
        state.results.is_empty(),
        "空 Query 同步重建列表（空索引 + 无历史）"
    );
    assert!(!state.results_stale, "空 Query 的同步列表就是当前状态");
    assert_eq!(
        state.app_search_worker.latest_seq(),
        1,
        "空 Query 不提交任务，只推进一次失效代际让在途搜索停下"
    );
}

#[test]
fn clearing_query_cancels_in_flight_app_search() {
    let mut state = test_state("k");
    state.refresh_results();
    let submitted = state.app_search_worker.latest_seq();
    let stale_generation = state.app_query_generation;
    let index_generation = state.index_generation;

    state.query.clear();
    state.refresh_results();

    assert!(
        state.app_search_worker.latest_seq() > submitted,
        "清空输入必须通知 worker 停止当前任务"
    );
    assert!(!state.results_stale, "清空后同步列表即当前状态");

    // 清空后即便在途任务仍把旧结果送回来，也不得落地。
    state.apply_app_search_ready(
        stale_generation,
        "k".into(),
        vec![settings_result()],
        0,
        index_generation,
    );
    assert!(
        state.results.is_empty(),
        "被取消的旧任务不得改变清空后的列表"
    );
}

#[test]
fn hiding_window_cancels_in_flight_app_search() {
    use crate::ui::actions::hide;
    let _guard = crate::ui::backend::PENDING_FULL_TEST_LOCK.lock().unwrap();

    let mut state = test_state("k");
    state.refresh_results();
    let submitted = state.app_search_worker.latest_seq();

    hide(&mut state);

    assert!(state.hidden);
    assert!(
        state.app_search_worker.latest_seq() > submitted,
        "隐藏窗口必须通知 worker 停止当前任务"
    );
}

#[test]
fn pin_toggle_on_non_empty_query_routes_through_worker() {
    let mut state = test_state("k");
    state.history = Some(test_history("pin"));
    let item = state.results[0].item.clone();
    let item_id = item.id.clone();
    let before = state.app_search_worker.latest_seq();

    let _ = menu_action(&mut state, item, MenuAction::TogglePin);

    assert!(state.history.as_ref().unwrap().pinned_ids().contains(&item_id));
    assert!(
        state.app_search_worker.latest_seq() > before,
        "Pin 与 Demote 必须共用同一条刷新路径（worker）"
    );
}

#[test]
fn manual_removal_adopts_completed_index_while_settings_and_empty_query_are_open() {
    use crate::ui::backend::{queue_pending_full_for_test, PENDING_FULL_TEST_LOCK};
    use crate::ui::interaction::update;
    use crate::ui::Message;

    let _guard = PENDING_FULL_TEST_LOCK.lock().unwrap();
    let mut state = test_state("");
    state.hidden = false;
    state.settings_open = true;
    state.history = Some(test_history("manual-remove"));
    let mut item = grok_full_index().apps.remove(0);
    item.source = "manual".into();
    let record_id = state
        .history
        .as_mut()
        .unwrap()
        .save_manual_app(&item.target, &item.display_name, &item.id)
        .unwrap();
    crate::ui::actions::load_manual_apps(&mut state);
    state.index.lock().unwrap().apps = vec![item.clone()];
    state.refresh_results();
    assert!(state.results.iter().any(|result| result.item.id == item.id));

    let _ = update(&mut state, Message::ManualRemove(record_id));
    let mut completed = crate::model::AppIndex::empty();
    completed.rebuild_retrieval();
    queue_pending_full_for_test(completed);
    let _ = update(&mut state, Message::FullIndexReady(0));
    let _ = update(&mut state, Message::CloseSettings);

    assert!(!state.settings_open);
    assert!(state
        .history
        .as_ref()
        .unwrap()
        .list_manual_apps()
        .unwrap()
        .is_empty());
    assert!(state.index.lock().unwrap().apps.is_empty());
    assert!(
        state.results.iter().all(|result| result.item.id != item.id),
        "移除完成后回空查询首页必须采用新快照，不能继续提供旧启动结果"
    );
}

#[test]
fn stale_or_disabled_file_results_are_rejected() {
    assert!(is_current_file_response(true, 4, "report", 4, "report"));
    assert!(!is_current_file_response(true, 5, "report", 4, "report"));
    assert!(!is_current_file_response(true, 4, "reports", 4, "report"));
    assert!(!is_current_file_response(false, 4, "report", 4, "report"));
}

#[test]
fn files_mode_ranks_file_hits_before_apps() {
    let mut state = test_state("test");
    state.files_mode = true;
    state.query = "test".into();

    let mut file_item = crate::model::AppItem::scanned(
        "file:c:\\tools\\test.png".into(),
        "test.png".into(),
        r"C:\Tools\test.png".into(),
        None,
        None,
        "file-search",
    );
    file_item.attach_search_fields();
    let file_hit = crate::model::SearchResult::scored(file_item, 400, "file");
    state.file_results = vec![file_hit];

    let mut app_item = crate::model::AppItem::scanned(
        "app:test".into(),
        "test runner".into(),
        r"C:\Apps\test.exe".into(),
        None,
        None,
        "start-menu",
    );
    app_item.attach_search_fields();
    let app_hit = crate::model::SearchResult::scored(app_item, 900, "exact");

    let generation = state.app_query_generation;
    let index_generation = state.index_generation;
    state.apply_app_search_ready(generation, "test".into(), vec![app_hit], 0, index_generation);

    assert!(!state.results.is_empty(), "文件模式下合并结果不得为空");
    assert_eq!(
        state.results[0].item.source, "file-search",
        "文件模式下 文件命中必须排在应用之前，实际 top={:?}",
        state.results.first().map(|r| &r.item.display_name)
    );
    assert!(
        state.results.iter().any(|r| r.item.source == "start-menu"),
        "文件优先不移除应用命中"
    );
    assert!(
        state.results
            .iter()
            .all(|r| r.item.source != "websearch" && r.item.source != "browser"),
        "文件模式已有文件结果时不得再插入网页搜索"
    );
}

#[test]
fn file_search_waiting_or_empty_never_becomes_web_search_results() {
    use crate::ui::interaction::update;
    use crate::ui::Message;

    let mut state = test_state("Mumu挂机");
    state.files_mode = true;
    state.file_query_in_flight = true;
    state.query_log = false;
    let task = update(
        &mut state,
        Message::AppSearchReady(0, "Mumu挂机".into(), vec![], 0, 0),
    );
    assert!(state.file_query_in_flight);
    assert!(
        state.results.is_empty(),
        "文件查询尚未返回时不得显示网页搜索代替结果"
    );
    assert_eq!(task.units(), 1);

    state.file_query_in_flight = false;
    let _ = update(
        &mut state,
        Message::AppSearchReady(0, "Mumu挂机".into(), vec![], 0, 0),
    );
    assert!(state.results.is_empty(), "文件无匹配时保持文件搜索语义");
    let file_generation = state.file_query_generation;
    let _ = update(
        &mut state,
        Message::FileSearchReady(file_generation, "Mumu挂机".into(), vec![], 0),
    );
    assert!(state.file_query_has_response, "空结果也标记查询已完成");
    state.file_query_in_flight = true;
    assert!(state.file_query_has_response, "后台刷新保留空结果状态");
    let _ = update(&mut state, Message::QueryChanged("Mumu助手".into()));
    assert!(!state.file_query_has_response, "更换关键词重新显示查询进度");
}

#[test]
fn background_file_refresh_preserves_navigation_without_scrolling() {
    use crate::model::{AppItem, SearchResult};
    use crate::ui::interaction::update;
    use crate::ui::{Message, NavigationMode};

    let mut state = test_state("report");
    state.files_mode = true;
    state.query_log = false;
    let hits: Vec<_> = (0..24)
        .map(|i| {
            SearchResult::scored(
                AppItem::scanned(
                    format!("file:{i}"),
                    format!("report-{i}.txt"),
                    format!(r"C:\Reports\report-{i}.txt"),
                    None,
                    None,
                    "file-search",
                ),
                400,
                "file",
            )
        })
        .collect();
    let file_generation = state.file_query_generation;
    let index_generation = state.index_generation;
    let _ = update(
        &mut state,
        Message::FileSearchReady(file_generation, "report".into(), hits.clone(), 0),
    );
    let generation = state.app_query_generation;
    let initial_task = update(
        &mut state,
        Message::AppSearchReady(generation, "report".into(), vec![], 0, index_generation),
    );
    assert_eq!(initial_task.units(), 1, "首次结果应定位到开头");
    let _ = update(&mut state, Message::HoverSelect(12));

    // 重复刷新、结果重排、选中项消失、列表缩短都不能把滚动位置顶回开头。
    let mut reordered = hits.clone();
    reordered.rotate_left(1);
    let mut removed = reordered.clone();
    removed.remove(11);
    let shortened = vec![hits[23].clone()];
    for (refreshed, expected_index, expected_id) in [
        (hits, 12, Some("file:12")),
        (reordered, 11, Some("file:12")),
        (removed, 11, Some("file:13")),
        (shortened, 0, Some("file:23")),
    ] {
        state.hover_suppressed = true;
        let _ = update(
            &mut state,
            Message::FileSearchReady(file_generation, "report".into(), refreshed, 0),
        );
        let generation = state.app_query_generation;
        let task = update(
            &mut state,
            Message::AppSearchReady(generation, "report".into(), vec![], 0, index_generation),
        );
        assert_eq!(task.units(), 0, "后台刷新不得发出滚动到顶部的操作");
        assert_eq!(state.selected, expected_index);
        assert_eq!(
            state
                .results
                .get(state.selected)
                .map(|hit| hit.item.id.as_str()),
            expected_id
        );
        assert_eq!(state.navigation_mode, NavigationMode::Results);
        assert!(state.hover_suppressed, "后台刷新保留键盘导航的悬停抑制");
        assert!(!state.results_stale, "刷新落地后仍可启动当前结果");
    }
}

#[test]
fn new_file_query_or_filter_resets_navigation_and_scroll() {
    use crate::ui::interaction::update;
    use crate::ui::{Message, NavigationMode};

    let mut state = test_state("report");
    state.files_mode = true;
    state.query_log = false;
    for change in [
        Message::QueryChanged("reports".into()),
        Message::FileFilterChanged(FileFilter::Documents),
        Message::ToggleFiles,
    ] {
        let generation = state.app_query_generation;
        let query = state.query.clone();
        let index_generation = state.index_generation;
        let _ = update(
            &mut state,
            Message::AppSearchReady(
                generation,
                query,
                vec![settings_result()],
                0,
                index_generation,
            ),
        );
        state.selected = state.results.len() - 1;
        state.navigation_mode = NavigationMode::Results;
        let _ = update(&mut state, change);
        let generation = state.app_query_generation;
        let query = state.query.clone();
        let index_generation = state.index_generation;
        let task = update(
            &mut state,
            Message::AppSearchReady(
                generation,
                query,
                vec![settings_result()],
                0,
                index_generation,
            ),
        );
        assert_eq!(task.units(), 1, "新查询、筛选或模式应重新定位");
        assert_eq!(state.selected, 0);
        assert_eq!(state.navigation_mode, NavigationMode::Input);
    }
}

#[test]
fn stale_app_response_does_not_scroll_or_change_navigation() {
    use crate::ui::interaction::update;
    use crate::ui::{Message, NavigationMode};

    let mut state = test_state("report");
    state.files_mode = true;
    state.query_log = false;
    state.selected = 0;
    state.navigation_mode = NavigationMode::Results;
    for response in [
        Message::AppSearchReady(1, "report".into(), vec![], 0, 0),
        Message::AppSearchReady(0, "old".into(), vec![], 0, 0),
        Message::AppSearchReady(0, "report".into(), vec![], 0, 1),
    ] {
        let task = update(&mut state, response);
        assert_eq!(task.units(), 0, "过期响应不得触发滚动");
        assert_eq!(state.selected, 0);
        assert_eq!(state.navigation_mode, NavigationMode::Results);
        assert_eq!(state.results[0].item.id, "kite:settings");
    }
}

#[test]
fn files_show_matches_beyond_the_first_twenty_in_one_response() {
    use crate::model::{AppItem, SearchResult};
    use crate::ui::interaction::update;
    use crate::ui::Message;

    let mut state = test_state("MuMu");
    state.files_mode = true;
    state.query_log = false;
    let hits = (0..200)
        .map(|i| {
            SearchResult::scored(
                AppItem::scanned(
                    format!("file:{i}"),
                    if i == 146 {
                        "MuMu挂机助手.exe".into()
                    } else {
                        format!("MuMu-{i}.txt")
                    },
                    format!(r"D:\Files\MuMu-{i}"),
                    None,
                    None,
                    "file-search",
                ),
                400,
                "file",
            )
        })
        .collect();
    let _ = update(
        &mut state,
        Message::FileSearchReady(0, "MuMu".into(), hits, 0),
    );
    let generation = state.app_query_generation;
    let _ = update(
        &mut state,
        Message::AppSearchReady(generation, "MuMu".into(), vec![], 0, 0),
    );
    assert_eq!(state.results.len(), 200);
    assert_eq!(state.results[146].item.display_name, "MuMu挂机助手.exe");
}

#[test]
fn identical_file_refresh_keeps_the_current_list_launchable() {
    use crate::ui::interaction::update;
    use crate::ui::Message;

    let mut state = test_state("MuMu");
    state.files_mode = true;
    state.query_log = false;
    let hits = vec![settings_result()];
    let _ = update(
        &mut state,
        Message::FileSearchReady(0, "MuMu".into(), hits.clone(), 0),
    );
    let generation = state.app_query_generation;
    let _ = update(
        &mut state,
        Message::AppSearchReady(generation, "MuMu".into(), vec![], 0, 0),
    );
    let submitted = state.app_search_worker.latest_seq();
    let _ = update(
        &mut state,
        Message::FileSearchReady(0, "MuMu".into(), hits, 0),
    );
    assert_eq!(state.app_search_worker.latest_seq(), submitted);
    assert_eq!(state.app_query_generation, generation);
    assert!(state.results_are_launchable());
}

#[test]
fn non_files_mode_still_appends_file_hits_after_apps() {
    let mut state = test_state("test");
    state.files_mode = false;
    state.query = "test".into();

    let mut file_item = crate::model::AppItem::scanned(
        "file:c:\\tools\\test.png".into(),
        "test.png".into(),
        r"C:\Tools\test.png".into(),
        None,
        None,
        "file-search",
    );
    file_item.attach_search_fields();
    state.file_results = vec![crate::model::SearchResult::scored(file_item, 400, "file")];

    let mut app_item = crate::model::AppItem::scanned(
        "app:test".into(),
        "test runner".into(),
        r"C:\Apps\test.exe".into(),
        None,
        None,
        "start-menu",
    );
    app_item.attach_search_fields();
    let app_hit = crate::model::SearchResult::scored(app_item, 900, "exact");

    let generation = state.app_query_generation;
    let index_generation = state.index_generation;
    state.apply_app_search_ready(generation, "test".into(), vec![app_hit], 0, index_generation);

    assert_eq!(
        state.results.first().map(|r| r.item.source.as_str()),
        Some("start-menu"),
        "非文件模式不应把未请求的文件结果抬到应用前"
    );
    assert!(
        state.results.iter().all(|r| r.item.source != "file-search"),
        "非文件模式不得合并 file_results"
    );
}

#[test]
fn changing_file_filter_invalidates_previous_query() {
    use super::super::interaction::update;
    use super::super::Message;

    let mut state = test_state("Kite");
    state.files_mode = true;
    state.file_query_generation = 4;
    let _ = update(
        &mut state,
        Message::FileFilterChanged(FileFilter::Images),
    );

    assert_eq!(state.query, "Kite");
    assert_eq!(state.file_filter, FileFilter::Images);
    assert_eq!(state.file_query_generation, 5);
    assert!(!is_current_file_response(
        true,
        state.file_query_generation,
        &state.query,
        4,
        "Kite"
    ));
}

#[test]
fn direct_path_offers_two_actions_for_files_and_one_for_directories() {
    let dir = std::env::temp_dir().join(format!(
        "kite-path-input-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("extensionless & 100%");
    std::fs::write(&file, b"test").unwrap();

    let file_hits = build_direct_path_results(&file.to_string_lossy());
    assert_eq!(file_hits.len(), 2);
    assert_eq!(file_hits[0].item.display_name, "打开文件");
    assert!(matches!(
        file_hits[0].action,
        ResultAction::OpenLocalPath { .. }
    ));
    assert_eq!(file_hits[1].item.display_name, "打开文件路径");
    assert!(matches!(
        file_hits[1].action,
        ResultAction::RevealPath { .. }
    ));

    let folder_hits = build_direct_path_results(&dir.to_string_lossy());
    assert_eq!(folder_hits.len(), 1);
    assert_eq!(folder_hits[0].item.display_name, "打开文件路径");
    assert!(matches!(
        folder_hits[0].action,
        ResultAction::RevealPath { .. }
    ));

    std::fs::remove_file(&file).unwrap();
    assert!(build_direct_path_results(&file.to_string_lossy()).is_empty());
    std::fs::remove_dir(&dir).unwrap();
}

#[test]
fn direct_path_actions_lead_and_replace_duplicate_file_hits() {
    let mut state = test_state(r"C:\Work\report.txt");
    let path = state.query.clone();
    let direct = vec![crate::model::SearchResult::scored(
        crate::model::AppItem::scanned(
            "direct:path".into(),
            "打开文件".into(),
            path.clone(),
            None,
            None,
            "direct-path",
        ),
        2000,
        "direct-path",
    )];
    let duplicate = crate::model::SearchResult::scored(
        crate::model::AppItem::scanned(
            "file:duplicate".into(),
            "report.txt".into(),
            path.to_uppercase(),
            None,
            None,
            "file-search",
        ),
        400,
        "file",
    );
    let mut hits = vec![duplicate, super::super::test_support::settings_result()];
    prepend_direct_path_results(&mut hits, &direct);
    assert_eq!(hits[0].item.id, "direct:path");
    assert_eq!(hits.len(), 2);

    state.direct_path_results = direct.clone();
    state.apply_app_search_ready(
        state.app_query_generation,
        state.query.clone(),
        hits,
        0,
        state.index_generation,
    );
    assert_eq!(state.results[0].item.id, "direct:path");
    assert_eq!(state.results.len(), 2);

    state.direct_path_generation = 2;
    state.query = r"C:\Work\other.txt".into();
    state.direct_path_results.clear();
    let _ = super::super::interaction::update(
        &mut state,
        super::super::Message::DirectPathReady(1, r"C:\Work\report.txt".into(), direct),
    );
    assert!(state.direct_path_results.is_empty());
}

#[test]
fn empty_query_lists_put_recent_before_pinned_fill() {
    use crate::model::AppItem;

    let app = |id: &str| {
        let mut item = AppItem::scanned(
            id.into(),
            id.into(),
            format!(r"C:\{id}.exe"),
            None,
            None,
            "start-menu",
        );
        item.attach_search_fields();
        item
    };
    let apps = vec![app("a"), app("b"), app("c")];
    let pinned = vec!["c".to_string()];

    let lists = build_empty_query_lists(&["b".into(), "c".into()], &pinned, &apps);
    assert!(
        lists.recent.iter().all(|h| h.item.id != "c"),
        "固定项不得重复出现在最近区"
    );
    assert_eq!(lists.pinned.len(), 1);
    assert_eq!(lists.pinned[0].item.id, "c");
    assert!(lists.recent.iter().any(|h| h.item.id == "b"));
}

#[test]
fn empty_query_pinned_follow_storage_order_and_cap() {
    use crate::model::AppItem;

    let app = |id: &str| {
        let mut item = AppItem::scanned(
            id.into(),
            id.into(),
            format!(r"C:\{id}.exe"),
            None,
            None,
            "start-menu",
        );
        item.attach_search_fields();
        item
    };
    // 10 个可固定应用；pinned_ids 模拟存储层 pinned_at DESC
    let apps: Vec<_> = (0..10).map(|i| app(&format!("p{i}"))).collect();
    let pinned: Vec<String> = (0..10).map(|i| format!("p{i}")).collect();

    let lists = build_empty_query_lists(&[], &pinned, &apps);
    assert_eq!(lists.pinned.len(), 8, "固定项最多 8");
    assert_eq!(
        lists.pinned[0].item.id, "p0",
        "必须按 pinned_ids 给定顺序截断，而非 HashSet 迭代序"
    );
    assert_eq!(lists.pinned[7].item.id, "p7");
    assert!(
        lists.pinned.iter().all(|h| h.item.id != "p8" && h.item.id != "p9"),
        "超出上限的固定项不得因哈希序挤入选中集合"
    );
}

#[test]
fn empty_query_filters_hidden_before_filling_recent_slots() {
    use crate::model::AppItem;

    let mut state = test_state("");
    let apps: Vec<_> = (0..17)
        .map(|i| {
            let mut item = AppItem::scanned(
                format!("app-{i}"),
                format!("App {i}"),
                format!(r"C:\Apps\app-{i}.exe"),
                None,
                None,
                "start-menu",
            );
            item.attach_search_fields();
            item
        })
        .collect();
    state.hidden_ids.insert("app-0".into());
    state.index.lock().unwrap().apps = apps;
    state.refresh_results();

    assert_eq!(state.results.len(), 16);
    assert!(state.results.iter().all(|result| result.item.id != "app-0"));
    assert_eq!(state.results[0].item.id, "app-1");
}

#[test]
fn stale_results_cannot_be_launched_until_current_query_lands() {
    use crate::ui::actions::launch_selected;

    // 结果已就绪：可启动
    let mut state = test_state("k");
    let _ = launch_selected(&mut state);
    assert!(state.settings_open, "就绪列表应可启动");

    // 提交新查询、结果尚未返回：列表保留旧内容，但启动必须被拒绝
    let mut state = test_state("k");
    state.query = "chrome".into();
    state.refresh_results();
    assert_eq!(state.results.len(), 1, "旧列表应继续显示，不闪空");
    let _ = launch_selected(&mut state);
    assert!(
        !state.settings_open,
        "新查询结果未返回前不得启动旧列表里的行"
    );

    // 结果落地后恢复可启动
    let generation = state.app_query_generation;
    let index_generation = state.index_generation;
    state.apply_app_search_ready(
        generation,
        "chrome".into(),
        vec![settings_result()],
        0,
        index_generation,
    );
    assert_eq!(
        state.results.first().map(|r| r.item.id.as_str()),
        Some("kite:settings"),
        "落地后第 0 行应仍是可启动的内置项"
    );
    let _ = launch_selected(&mut state);
    assert!(state.settings_open, "新结果落地后应恢复启动资格");
}

#[test]
fn alias_change_invalidates_base_cache_and_resubmits() {
    use crate::ui::actions::refresh_after_alias_change;

    let mut state = test_state("k");
    let epoch = state.base_hit_cache.epoch();
    state
        .base_hit_cache
        .insert_if_epoch(epoch, 0, "k", Vec::new());
    assert!(!state.base_hit_cache.is_empty(), "先让缓存里有一条");

    let before = state.app_search_worker.latest_seq();
    refresh_after_alias_change(&mut state);

    assert!(
        state.base_hit_cache.is_empty(),
        "别名变化必须清空基础候选缓存"
    );
    assert!(
        state.app_search_worker.latest_seq() > before,
        "别名变化要与逐键输入走同一条刷新入口（在途请求由此作废）"
    );
}

/// 关闭查询日志后，`qlog` 必须直接返回：一旦它仍然构造消息，`unreachable!` 就会 panic。
/// 不构造消息 ⇒ 不调用 `plog` ⇒ 按键路径上没有同步文件写入。
/// 按键频率上的日志（Alt 按下/抬起、IME 组合/提交、查询刷新）共用这一个闸门。
#[test]
fn query_log_off_never_builds_the_message() {
    let mut state = test_state("k");
    state.query_log = false;

    state.qlog(|| unreachable!("关闭查询日志后不得构造日志消息"));
}

/// 开关只影响日志：关掉之后输入事件处理本身照旧。
#[test]
fn query_log_off_leaves_input_handlers_working() {
    use crate::ui::interaction::update;

    let mut state = test_state("");
    state.query_log = false;

    let _ = update(&mut state, crate::ui::Message::Composing(true));
    assert!(state.ime_composing, "关掉日志不得影响 IME 组合态");
    let _ = update(&mut state, crate::ui::Message::Composing(false));
    assert!(!state.ime_composing);
    let _ = update(&mut state, crate::ui::Message::ImeCommit("你好".into()));
}

/// 默认保留可诊断性：开关开启时查询日志照常构造并写出。
#[test]
fn query_log_on_still_emits_by_default() {
    let state = test_state("k");
    assert!(state.query_log, "查询日志必须默认开启");

    let built = std::cell::Cell::new(0);
    state.qlog(|| {
        built.set(built.get() + 1);
        "app search ready generation=1".to_string()
    });

    assert_eq!(built.get(), 1, "开启时查询日志必须照常发射");
}

/// 开关只是日志闸门：同一查询在开／关两种状态下，结果顺序、代际与缓存完全一致。
#[test]
fn query_log_switch_does_not_change_results_or_cache() {
    let run = |query_log: bool| {
        let mut state = test_state("k");
        state.query_log = query_log;
        // 先让缓存里有内容，确认开关既不写入也不清空缓存。
        let epoch = state.base_hit_cache.epoch();
        state
            .base_hit_cache
            .insert_if_epoch(epoch, 0, "k", Vec::new());

        state.refresh_results();
        let generation = state.app_query_generation;
        let index_generation = state.index_generation;
        state.apply_app_search_ready(
            generation,
            "k".into(),
            vec![settings_result()],
            0,
            index_generation,
        );
        state
    };

    let on = run(true);
    let off = run(false);

    let ids = |s: &crate::ui::State| {
        s.results
            .iter()
            .map(|r| (r.item.id.clone(), r.score, r.matched_by.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&on), ids(&off), "开关不得改变结果内容与顺序");
    assert_eq!(
        on.app_query_generation, off.app_query_generation,
        "开关不得改变查询代际"
    );
    assert_eq!(on.results_stale, off.results_stale);
    assert_eq!(
        on.base_hit_cache.epoch(),
        off.base_hit_cache.epoch(),
        "开关不得推动缓存代际"
    );
    assert_eq!(on.base_hit_cache.is_empty(), off.base_hit_cache.is_empty());
    assert!(!off.base_hit_cache.is_empty(), "关掉日志不得顺手清空缓存");
}

/// 切换开关的消息只落盘：不重跑搜索、不定代际、不动结果与缓存。
#[test]
fn set_query_log_toggle_leaves_search_state_untouched() {
    use crate::ui::interaction::update;

    let mut state = test_state("k");
    state.refresh_results();
    let generation = state.app_query_generation;
    let index_generation = state.index_generation;
    let submitted = state.app_search_worker.latest_seq();
    let stale = state.results_stale;
    let epoch = state.base_hit_cache.epoch();
    let results = state.results.len();

    let _ = update(&mut state, crate::ui::Message::SetQueryLog(false));

    assert!(!state.query_log, "开关必须真的落到位");
    assert_eq!(state.app_query_generation, generation);
    assert_eq!(state.index_generation, index_generation);
    assert_eq!(state.results_stale, stale);
    assert_eq!(state.results.len(), results);
    assert_eq!(state.base_hit_cache.epoch(), epoch, "不得失效缓存");
    assert_eq!(
        state.app_search_worker.latest_seq(),
        submitted,
        "切换日志开关不得重新提交搜索"
    );
}
