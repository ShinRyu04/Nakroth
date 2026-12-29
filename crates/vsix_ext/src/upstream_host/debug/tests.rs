use super::*;
use crate::debugger::DapStdioClient;

fn launch(session: &mut Session) {
    session.debug_request(41, "$startDebugging", &[Value::Null, json!({"request":"launch","type":"fixture","name":"Run","program":"${workspaceFolder}/main.rs"})]).unwrap();
}

fn next_prompt(events: &mpsc::Receiver<Event>) -> String {
    let Event::QuickPickRequest {
        request_id, items, ..
    } = events.try_recv().unwrap()
    else {
        panic!("expected consent prompt")
    };
    assert_eq!(items[0].index, 0);
    request_id
}

#[test]
fn hosted_debug_requires_approval_and_real_launch_response() {
    let root = tempfile::tempdir().unwrap();
    let files = workspace::Services::new(root.path(), root.path().into(), &[], None).unwrap();
    let (socket, _peer) = Stream::pair().unwrap();
    let (tx, events) = mpsc::sync_channel(16);
    let mut session = Session::new(socket, tx, files);
    session
        .debug_request(
            1,
            "$registerDebugAdapterDescriptorFactory",
            &[json!("fixture"), json!(0)],
        )
        .unwrap();
    launch(&mut session);
    assert!(session.debug.run.is_none());
    session.prompt_for_trust(None).unwrap();
    let trust = next_prompt(&events);
    session
        .trust_response(&json!({"request_id":trust,"selected_index":1}))
        .unwrap();
    launch(&mut session);
    let prompt = next_prompt(&events);
    session
        .debug_input(&json!({"type":"quick_pick_response","request_id":prompt,"selected_index":0}))
        .unwrap();
    assert!(session.debug.run.is_none());
    session
        .debug_request(
            2,
            "$registerDebugConfigurationProvider",
            &[
                json!("fixture"),
                json!(1),
                json!(false),
                json!(true),
                json!(true),
                json!(3),
            ],
        )
        .unwrap();
    launch(&mut session);
    assert!(events.try_recv().is_err());
    let mut cfg = session.debug.run.as_ref().unwrap().config.clone();
    cfg["resolved"] = json!(true);
    assert!(session.debug_reply(session.sequence, &cfg, false).unwrap());
    cfg = session.debug.run.as_ref().unwrap().config.clone();
    assert!(!cfg["program"].as_str().unwrap().contains("${"));
    assert!(session.debug_reply(session.sequence, &cfg, false).unwrap());
    let prompt = next_prompt(&events);
    session
        .debug_input(&json!({"type":"quick_pick_response","request_id":prompt,"selected_index":1}))
        .unwrap();
    let Event::DebugAdapter {
        id,
        config,
        events: inbox,
        ..
    } = events.try_recv().unwrap()
    else {
        panic!("expected transport")
    };
    assert_eq!(config["resolved"], true);
    let handle = session.debug.run.as_ref().unwrap().handle;
    let (send, commands) = mpsc::channel();
    let mut client =
        DapStdioClient::hosted(inbox.lock().unwrap().take().unwrap(), move |message| {
            send.send(json!({"type":"debug_message","id":id,"message":message}))?;
            Ok(())
        });
    client.begin_launch(config).unwrap();
    session.debug_input(&commands.try_recv().unwrap()).unwrap();
    assert!(session
        .debug_reply(session.sequence, &Value::Null, false)
        .unwrap());
    let accept = |session: &mut Session, h, seq, command| {
        session
            .debug_request(
                9,
                "$acceptDAMessage",
                &[
                    json!(h),
                    json!({"type":"response","command":command,"request_seq":seq,"success":true}),
                ],
            )
            .unwrap()
    };
    accept(&mut session, handle + 1, 1, "initialize");
    assert!(client.poll_events().is_empty());
    accept(&mut session, handle, 1, "initialize");
    assert!(matches!(
        client.poll_events().as_slice(),
        [DapEvent::Response { success: true, .. }]
    ));
    client.initialized(&json!({})).unwrap();
    session.debug_input(&commands.try_recv().unwrap()).unwrap();
    accept(&mut session, handle, 99, "launch");
    assert_eq!(session.debug.run.as_ref().unwrap().waiting, Some(41));
    accept(&mut session, handle, 2, "launch");
    assert!(session.debug.run.as_ref().unwrap().waiting.is_none());
    drop(client);
    session.debug_input(&commands.try_recv().unwrap()).unwrap();
    assert!(session.debug.run.is_none());
    session
        .debug_request(3, "$unregisterDebugConfigurationProvider", &[json!(3)])
        .unwrap();
    session
        .debug_request(4, "$unregisterDebugAdapterDescriptorFactory", &[json!(0)])
        .unwrap();
    assert!(session.debug.providers.is_empty() && session.debug.factories.is_empty());
}

#[test]
fn cancelled_dynamic_provider_replies_cannot_start_an_adapter() {
    let root = tempfile::tempdir().unwrap();
    let files = workspace::Services::new(root.path(), root.path().into(), &[], None).unwrap();
    let (socket, _peer) = Stream::pair().unwrap();
    let (tx, events) = mpsc::sync_channel(8);
    let mut session = Session::new(socket, tx, files);
    session.prompt_for_trust(None).unwrap();
    let trust = next_prompt(&events);
    session.trust_response(&json!({"request_id":trust,"selected_index":1})).unwrap();
    let request = |req,method:&str,args:Vec<Value>| Message::Request {req,rpc_id:14,method:method.to_string(),args:args.into_iter().map(Arg::Json).collect(),cancellable:false};
    session.route(request(1,"$registerDebugTypes",vec![json!(["fixture"])])).unwrap();
    session.route(request(2,"$registerDebugConfigurationProvider",vec![json!("fixture"),json!(2),json!(true),json!(false),json!(false),json!(7)])).unwrap();
    session.route(request(3,"$startDebugging",vec![Value::Null,json!("Dynamic")])).unwrap();
    let pending = session.sequence;
    assert!(session.debug.run.is_some());
    session.route(request(4,"$unregisterDebugConfigurationProvider",vec![json!(7)])).unwrap();
    assert!(session.debug.run.is_none());
    session.route(Message::ReplyOk {req:pending, value:Reply::Json(json!([{"type":"fixture","request":"attach","name":"Dynamic"}]))}).unwrap();
    assert!(events.try_recv().is_err());
    launch(&mut session);
    let prompt=next_prompt(&events);
    session.cancel_debug(41).unwrap();
    session.debug_input(&json!({"type":"quick_pick_response","request_id":prompt,"selected_index":1})).unwrap();
    assert!(events.try_recv().is_err());
}
