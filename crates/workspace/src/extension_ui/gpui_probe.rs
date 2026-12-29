use super::*;
use gpui::{size, Application, Bounds, WindowBounds, WindowOptions};
use std::{cell::Cell, fs, rc::Rc};

#[test]
#[ignore = "requires Windows desktop, Node and an isolated GPUI process"]
fn status_command_docks_and_moves_one_live_webview() {
    // Workspace startup also discovers CLI profiles outside Nakroth's data directory.
    let Some(profile) = std::env::var_os("NAKROTH_DOCK_TEST_PROFILE") else {
        let root = std::env::temp_dir().join(format!("nk-dock-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let mut test = std::process::Command::new(std::env::current_exe().unwrap());
        test.env_clear().current_dir(&root);
        for name in ["SystemRoot", "WINDIR", "ComSpec", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "PATHEXT"] {
            if let Some(value) = std::env::var_os(name) { test.env(name, value); }
        }
        let node = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .find(|dir| dir.join("node.exe").is_file()).expect("Node is required");
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        test.env("PATH", std::env::join_paths([node, system]).unwrap());
        for name in ["NAKROTH_DOCK_TEST_PROFILE", "USERPROFILE", "HOME", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"] {
            test.env(name, &root);
        }
        let status = test.args(["--ignored", "--exact", std::thread::current().name().unwrap(), "--nocapture", "--test-threads=1"])
            .status().unwrap();
        assert!(status.success(), "isolated GPUI probe failed");
        assert!(root.join("project/fixture.txt").is_file(), "probe did not run");
        return;
    };
    let root = std::path::PathBuf::from(profile);
    assert_eq!(root, std::env::current_dir().unwrap());
    for name in ["USERPROFILE", "HOME", "APPDATA", "LOCALAPPDATA"] {
        assert_eq!(std::env::var_os(name).as_deref(), Some(root.as_os_str()));
    }
    crate::configure_windowed_webviews();
    paths::set_override_root(root.clone()).unwrap();
    let project = root.join("project");
    let dir = paths::vscode_extensions_dir().join("sample.dock-1.0.0");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("fixture.txt"), "    α\n\tβ").unwrap();
    fs::write(dir.join("math.js"), "export const increment = n => n + 1;").unwrap();
    fs::write(dir.join("panel.css"), "#answer { padding-left: 13px; } body { height: 200vh; }").unwrap();
    fs::write(dir.join("fixture.wasm"), [0, 97, 115, 109, 1, 0, 0, 0]).unwrap();
    fs::write(dir.join("panel.js"), r#"
        const api = acquireVsCodeApi();
        const answer = document.querySelector('#answer');
        const input = document.querySelector('input');
        const {increment} = await import('./math.js');
        const wasm = await WebAssembly.instantiateStreaming(fetch(new URL('./fixture.wasm', import.meta.url)));
        const restored = api.getState()?.value;
        if (restored === 42) api.postMessage({kind:'reloaded'});
        addEventListener('message', async ({data}) => {
            if (data.kind === 'check') {
                api.postMessage({kind:'retained',value:api.getState()?.value, input:input.value});
                return;
            }
            if (data.kind !== 'challenge') return;
            input.focus();
            input.setRangeText('fixture');
            scrollTo(0, 25);
            api.setState({value:increment(data.value)});
            answer.textContent = String(api.getState().value);
            api.postMessage({kind:'result', value:answer.textContent,
                styled:getComputedStyle(answer).paddingLeft, wasm:!!wasm.instance,
                focused:document.activeElement === input, scrolled:scrollY === 25,
                theme:document.body.dataset.vscodeThemeKind, dpi:devicePixelRatio,
                width:innerWidth, height:innerHeight});
        });
    "#).unwrap();
    fs::write(
        dir.join("package.json"),
        r#"{
        "name":"dock","publisher":"sample","version":"1.0.0","main":"./extension.js",
        "engines":{"vscode":"^1.95.0"},"contributes":{
            "commands":[{"command":"sample.start","title":"Start"}],
            "viewsContainers":{"activitybar":[{"id":"demo","title":"Assistant","icon":"logo.svg"},{"id":"other","title":"Assistant","icon":"logo.svg"}]},
            "views":{"demo":[{"type":"webview","id":"demo.panel","name":"Assistant","when":"!sample.hidden"},{"id":"demo.tree","name":"Tree","when":"sample.hidden"}],"other":[{"id":"other.tree","name":"Other"}]} 
        }}"#,
    )
    .unwrap();
    fs::write(dir.join("logo.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><circle cx="12" cy="12" r="8" fill="currentColor"/></svg>"#).unwrap();
    fs::write(dir.join("extension.js"),r#"const v=require('vscode');
        exports.activate=ctx=>{
            const button=v.window.createStatusBarItem('dock',1,7);
            button.tooltip='Show fixture';
            const right=v.window.createStatusBarItem('details',2,3);
            right.text='$(sync~spin) Details';
            right.accessibilityInformation={label:'Sync details'};
            right.backgroundColor=new v.ThemeColor('statusBarItem.warningBackground');
            right.show();
            ctx.subscriptions.push(right);
            ctx.subscriptions.push(button,
                v.commands.registerCommand('sample.start',()=>{
                    button.text='Panel'; button.command={command:'sample.click',title:'Show',arguments:['demo']}; button.show();
                }),
                v.commands.registerCommand('sample.click',arg=>v.commands.executeCommand('workbench.view.extension.'+arg)),
                v.window.registerWebviewViewProvider('demo.panel',{
                    resolveWebviewView(view){
                        view.title='Fixture';
                        view.description='Active';
                        view.badge={value:4,tooltip:'Unread'};
                        const web = view.webview;
                        web.options = {enableScripts:true,localResourceRoots:[ctx.extensionUri]};
                        const asset = name => web.asWebviewUri(v.Uri.joinPath(ctx.extensionUri,name));
                        ctx.subscriptions.push(web.onDidReceiveMessage(msg => {
                            if (msg.kind === 'retained' && msg.value === 42 && msg.input === 'fixture') {
                                web.html += '<!-- reload -->';
                                return;
                            }
                            if (msg.kind === 'reloaded') {
                                button.text='State restored';
                                return;
                            }
                            if (msg.kind === 'result' && msg.value === '42' && msg.styled === '13px' && msg.wasm && msg.width > 0 && msg.height > 0 && msg.focused && msg.scrolled && msg.theme && msg.dpi > 0) {
                                button.text = 'WebView round trip 42';
                            }
                        }));
                        web.html=`<!doctype html><html><head>
                            <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'">
                            <link rel="stylesheet" href="${asset('panel.css')}"></head>
                            <body><input><output id="answer"></output><script type="module" src="${asset('panel.js')}"></script></body></html>`;
                        web.postMessage({kind:'challenge',value:41});
                        let hidden=false;
                        view.onDidChangeVisibility(()=>{
                            if (!view.visible) { hidden=true; right.hide(); }
                            else if (hidden) { web.postMessage({kind:'check'}); right.dispose(); }
                        });
                    }
                }, {webviewOptions:{retainContextWhenHidden:true}}));
        };"#).unwrap();
    let finished = Rc::new(Cell::new(false));
    let result = finished.clone();
    Application::new().run(move |cx: &mut App| {
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1100.), px(680.)),
                cx,
            ))),
            focus: false,
            show: true,
            ..Default::default()
        };
        let handle = cx
            .open_window(opts, move |_, cx| {
                cx.new(|cx| {
                    let mut ws = Workspace::new(
                        None,
                        Some(project.to_string_lossy().into_owned()),
                        cx.focus_handle(),
                    );
                    assert_eq!(ws.rail_extensions(cx).len(), 2);
                    ws.open_path_in_editor(project.join("fixture.txt"), None);
                    ws.execute_extension_command("sample.start");
                    ws
                })
            })
            .unwrap();
        cx.spawn(async move |cx| {
            let mut phase = 0;
            let mut diagnosed=false;
            let mut original = String::new();
            let mut left_bounds = None;
            let mut prior_bottom = None;
            let mut last_status=String::new();
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(20) {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                handle
                    .update(cx, |ws, _, cx| {
                        ws.poll_node_ext_host();
                        let kind = "demo.panel";
                        if phase == 1 && start.elapsed() > Duration::from_secs(12) && !diagnosed {
                            eprintln!("Dock width {} progress {} view {}",ws.docks.left_width,ws.left_slide.progress,ws.render_extension_side(false,cx).is_some());
                            diagnosed = true;
                        }
                        let state=format!("phase={phase} side={:?} host={} pending={} failed={} panels={} ready={} html={} visible={} error={:?} events={:?}",
                            ws.extension_ui.selected,ws.node_ext_host.is_some(),ws.extension_ui.pending.len(),ws.extension_ui.failed.len(),ws.extension_ui.panels.len(),
                            ws.embedded_panels.values().any(|p| p.is_ready()),ws.extension_ui.panels.values().any(|p| !p.preview.is_empty()),
                            ws.embedded_panels.keys().any(|id|ws.extension_panel_visible(id)),ws.embedded_panels.values().find_map(|p|p.error.borrow().clone()),
                            ws.output_channels.lines("Extensions").iter().rev().take(3).collect::<Vec<_>>());
                        if last_status!=state {eprintln!("{state}");last_status=state;}
                        match phase {
                            0 => {
                                if let Some(key) = ws
                                    .ext_status_items
                                    .iter()
                                    .find(|(_, i)| i.text == "Panel")
                                    .map(|(k, _)| k.clone())
                                {
                                    let item = &ws.ext_status_items[&key];
                                    assert!(item.left && item.priority == 7 && ws.status_has_action(item));
                                    assert_eq!(item.tooltip, "Show fixture");
                                    let right = ws.ext_status_items.values().find(|i| i.text == "$(sync~spin) Details").unwrap();
                                    assert!(!right.left && right.priority == 3);
                                    assert_eq!(right.background, "statusBarItem.warningBackground");
                                    assert_eq!(right.tooltip, "Sync details");
                                    ws.run_status_item(&key);
                                    phase = 1;
                                }
                            }
                            1 => {
                                if let Some(p) = ws.extension_ui.panels.get(kind) {
                                    if ws.embedded_panels[&p.id].is_ready() && ws.ext_status_items.values().any(|item| item.text == "WebView round trip 42") {
                                        assert_eq!(
                                            ws.extension_ui.selected[0].as_deref(),
                                            Some(kind)
                                        );
                                        original = p.id.clone();
                                        ws.refresh_extension_catalog();
                                        assert!(ws.extension_panel_visible(&original));
                                        let v = ws.side_views().find(|(_, v)| v.view == kind).unwrap().1.clone();
                                        assert_eq!(ws.extension_tooltip(&v), "Fixture · Active · Unread");
                                        assert_eq!(ws.extension_badge(kind).as_deref(), Some("4"));
                                        let bounds = ws.embedded_panels[&original].visible_bounds().unwrap();
                                        assert!(bounds.right > bounds.left && bounds.bottom > bounds.top);
                                        left_bounds = Some(bounds);
                                        ws.select_side_view(&v, true);
                                        phase = 2;
                                    }
                                }
                            }
                            2 => {
                                assert_eq!(ws.extension_ui.selected[1].as_deref(), Some(kind));
                                assert!(ws.extension_panel_visible(&original));
                                let Some(right) = ws.embedded_panels[&original].visible_bounds() else { return };
                                if right.left <= left_bounds.unwrap().left || ws.right_slide.progress < 1.0 { return; }
                                prior_bottom = Some((ws.docks.active_bottom_tab, ws.docks.bottom_visible));
                                ws.show_bottom(kind);
                                phase = 3;
                            }
                            3 => {
                                let Some(bottom) = ws.embedded_panels[&original].visible_bounds() else { return };
                                if bottom.top <= left_bounds.unwrap().top { return; }
                                assert!(ws.bottom_extension_active());
                                assert!(ws.extension_panel_visible(&original));
                                ws.open_in_editor(kind, true);
                                assert_eq!((ws.docks.active_bottom_tab, ws.docks.bottom_visible), prior_bottom.unwrap());
                                phase = 4;
                            }
                            4 => {
                                let Some(editor) = ws.embedded_panels[&original].visible_bounds() else { return };
                                assert!(editor.left > left_bounds.unwrap().left);
                                assert_eq!(
                                    ws.visible_extension_panel_id(),
                                    Some(original.as_str())
                                );
                                assert!(ws.focus_contributed_view("demo.panel.focus"));
                                assert_eq!(ws.dock_kind(&original), Some(kind));
                                assert_eq!(ws.webview_servers.len(), 1);
                                ws.standalone_page = StandalonePage::Extensions;
                                ws.ext_tab_installed = true;
                                assert!(!ws.extension_panel_visible(&original));
                                phase = 5;
                            }
                            5 => {
                                if ws.embedded_panels[&original].visible_bounds().is_some() { return; }
                                ws.standalone_page = StandalonePage::None;
                                assert!(ws.extension_panel_visible(&original));
                                phase = 6;
                            }
                            6 => {
                                if !ws.ext_status_items.values().any(|item| item.text == "State restored") { return; }
                                assert!(ws.embedded_panels[&original].visible_bounds().is_some());
                                assert!(!ws.ext_status_items.values().any(|item| item.text == "$(sync~spin) Details"));
                                ws.mode = WorkspaceMode::Chat;
                                ws.docks.left_visible = false;
                                ws.input_target = InputTarget::Editor;
                                ws.settings_open = true;
                                ws.extension_ui.context.insert("sample.hidden".into(), Value::Bool(true));
                                ws.dismiss_hidden_views();
                                assert!(ws.mode == WorkspaceMode::Chat && ws.settings_open && !ws.docks.left_visible);
                                assert!(matches!(ws.input_target, InputTarget::Editor));
                                assert_eq!(ws.extension_ui.selected[0].as_deref(), Some("demo.tree"));
                                ws.settings.tab_size = 7;
                                let editor = ws.open_tabs.iter_mut().find_map(|tab| match &mut tab.kind {
                                    OpenDocumentKind::Code(ed) => Some(ed), _ => None,
                                }).unwrap();
                                editor.extension_tab_size = Some(8);
                                editor.extension_indent_size = Some(2);
                                editor.extension_insert_spaces = Some(false);
                                editor.extension_line_numbers = Some(0);
                                editor.extension_cursor_style = Some(3);
                                ws.settings
                                    .disabled_js_extensions
                                    .push("sample.dock".into());
                                ws.reload_vsix_runtime_and_host();
                                assert!(ws.rail_extensions(cx).is_empty());
                                assert!(
                                    ws.webview_servers.is_empty() && ws.ext_status_items.is_empty()
                                );
                                assert!(ws.embedded_panels.is_empty());
                                let editor = ws.open_tabs.iter().find_map(|tab| match &tab.kind {
                                    OpenDocumentKind::Code(ed) => Some(ed), _ => None,
                                }).unwrap();
                                assert_eq!(editor.tab_size, 7);
                                assert_eq!((editor.extension_tab_size, editor.extension_indent_size, editor.extension_insert_spaces,
                                    editor.extension_line_numbers, editor.extension_cursor_style), (None, None, None, None, None));
                                phase = 7;
                            }
                            _ => {}
                        }
                        cx.notify();
                    })
                    .unwrap();
                let window: gpui::AnyWindowHandle = handle.into();
                window
                    .update(cx, |_, w, cx| {
                        w.refresh();
                        w.draw(cx).clear();
                    })
                    .unwrap();
                if phase == 7 {
                    result.set(true);
                    break;
                }
            }
            eprintln!("Dock lifecycle phase {phase} of 7");
            let _ = cx.update(|app| app.quit());
        })
        .detach();
    });
    assert!(finished.get());
}
