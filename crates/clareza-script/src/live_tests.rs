use std::collections::VecDeque;

use serde_json::json;

use super::*;
use crate::message::{Job, Limits, Text};
use crate::sandbox::{self, Ran};

/// The program, with what happens in the windows already in line.
#[derive(Default)]
struct Program {
    next: RefCell<VecDeque<ToScript>>,
    said: RefCell<Vec<Event>>,
    last: Cell<u64>,
}

impl Outside for Program {
    fn tell(&self, event: &Event) -> Result<(), String> {
        let copy = serde_json::to_vec(event).unwrap();
        (self.said.borrow_mut()).push(serde_json::from_slice(&copy).unwrap());
        Ok(())
    }

    fn number(&self) -> u64 {
        self.last.set(self.last.get() + 1);
        self.last.get()
    }

    /// Everything is answered with what was asked.
    fn wait(&self, id: u64) -> Reply {
        let said = self.said.borrow();
        let asked = said.iter().find_map(|e| match e {
            Event::Call { id: i, args, .. } if *i == id => Some(Ok(json!({ "values": args }))),
            Event::Measure { id: i, text } if *i == id => {
                Some(Ok(json!([text.text.len() as f32 * 7.0, text.size])))
            }
            _ => None,
        });
        asked.unwrap_or_else(|| Err("?".into()))
    }

    fn next(&self) -> Option<ToScript> {
        if let Some(next) = self.next.borrow_mut().pop_front() {
            return Some(next);
        }
        // Whatever still waits gets its reply at the end of the line.
        let id = self.said.borrow().iter().find_map(|e| match e {
            Event::Call { id, name, .. } if name != SCREEN => Some((*id, name == PICTURE)),
            _ => None,
        })?;
        let (id, picture) = id;
        let mut said = self.said.borrow_mut();
        said.retain(|e| !matches!(e, Event::Call { id: i, .. } if *i == id));
        let reply = Ok(if picture {
            json!([1, 2])
        } else {
            json!("late")
        });
        Some(ToScript::Reply { id, reply })
    }

    fn stopped(&self) -> u64 {
        0
    }

    fn file(&self, _: &str) -> Text {
        Err("no files".into())
    }
}

fn job(source: &str) -> Job {
    Job {
        source: source.to_owned(),
        file: None,
        args: json!({}),
        functions: ["ask", SCREEN].map(str::to_owned).into(),
        limits: Limits::default(),
        language: "en".into(),
    }
}

fn input(turn: u64, what: &str, args: &[Value]) -> ToScript {
    let now = json!({ "x": 3, "y": 4, "buttons": [1], "keys": ["a"], "width": 200, "height": 100 });
    let mut all = vec![now];
    all.extend_from_slice(args);
    ToScript::Input(Input {
        turn,
        window: 1,
        what: what.into(),
        args: all,
        time: Duration::from_millis(300),
    })
}

/// What it said while it answered these.
fn after_all(source: &str, inputs: Vec<ToScript>) -> Vec<Event> {
    let program = Rc::new(Program {
        next: RefCell::new(inputs.into()),
        ..Program::default()
    });
    let Ran { result, live, .. } = sandbox::run(&job(source), program.clone());
    result.unwrap();
    live.expect("it left a window open").serve();
    program.said.take()
}

fn turns(said: &[Event]) -> Vec<(u64, Option<String>)> {
    (said.iter())
        .filter_map(|e| match e {
            Event::Turned { turn, error, .. } => {
                Some((*turn, error.as_ref().map(ToString::to_string)))
            }
            _ => None,
        })
        .collect()
}

fn frame(said: &[Event]) -> &[Op] {
    let ops = said.iter().find_map(|e| match e {
        Event::Frame { ops, .. } => Some(ops),
        _ => None,
    });
    ops.expect("no drawing")
}

fn printed(said: &[Event]) -> Vec<&str> {
    (said.iter())
        .filter_map(|e| match e {
            Event::Print(line) => Some(&**line),
            _ => None,
        })
        .collect()
}

#[test]
fn without_a_window_it_ends_as_always() {
    let program = Rc::new(Program::default());
    let ran = sandbox::run(&job("return 1"), program);
    assert_eq!(ran.result.unwrap(), json!(1));
    assert!(ran.live.is_none());
    // And with one that closed.
    let ran = sandbox::run(&job("clareza.open{}:close()"), Rc::new(Program::default()));
    assert!(ran.live.is_none());
}

#[test]
fn it_says_what_each_window_asks_for() {
    let source = "local w = clareza.open{ title = 'x', draw = function() end }
        function w.keypressed() end
        w:redraw()";
    let ran = sandbox::run(&job(source), Rc::new(Program::default()));
    let wants = ran.live.unwrap().wants();
    assert_eq!(wants[&1].events, ["draw", "keypressed"]);
    assert!(wants[&1].redraw);
}

#[test]
fn it_draws_with_the_place_and_the_size_of_the_moment() {
    let source = "local w, g = clareza.open{}, clareza.graphics
        function w.draw()
          g.setColor(1, 0, 0)
          g.push() g.translate(10, 20) g.scale(2)
          g.rectangle('fill', 1, 1, 5, 5)
          g.pop()
          g.setColor{ 0, 1, 0, 0.5 }
          g.line(0, 0, w.width, w.height)
          g.printf('hi', 0, 0, 90, 'center')
          g.circle('line', 5, 5, 0 / 0)
        end";
    let said = after_all(source, vec![input(1, "frame", &[])]);
    assert_eq!(turns(&said), [(1, None)]);
    let ops = frame(&said);
    assert_eq!(ops.len(), 3, "{ops:?}");
    assert_eq!(
        ops[0],
        Op::Rect {
            at: [12.0, 22.0],
            size: [10.0, 10.0],
            round: 0.0,
            width: None,
            color: [255, 0, 0, 255]
        }
    );
    assert!(
        matches!(&ops[1], Op::Line { points, color: [0, 255, 0, 128], .. }
        if points[1] == [200.0, 100.0])
    );
    assert!(
        matches!(&ops[2], Op::Text { text, align: Align::Center, .. }
        if text.wrap == Some(90.0) && text.size == 14.0)
    );
}

#[test]
fn a_call_does_not_hold_the_other_turns() {
    let source = "local w = clareza.open{}
        function w.mousepressed(x, y, button)
          print('before', x, y, button)
          print(clareza.ask{ 1 })
        end
        function w.draw() print('drew') end";
    let said = after_all(
        source,
        vec![
            input(1, "mousepressed", &[json!(5), json!(6), json!(1)]),
            input(2, "frame", &[]),
        ],
    );
    assert_eq!(printed(&said), ["before\t5\t6\t1", "drew", "late"]);
    assert_eq!(turns(&said), [(2, None), (1, None)]);
}

#[test]
fn where_it_cannot_stop_everything_waits() {
    // Inside `table.sort` and inside a coroutine of the script.
    let source = "local w = clareza.open{}
        function w.mousepressed()
          local t = { 2, 1 }
          table.sort(t, function(a, b) clareza.ask{} return a < b end)
          local own = coroutine.wrap(function() clareza.ask{} coroutine.yield('own') end)
          print(t[1], own())
        end";
    let said = after_all(source, vec![input(1, "mousepressed", &[])]);
    assert_eq!(printed(&said), ["1\town"]);
    assert_eq!(turns(&said), [(1, None)]);
}

#[test]
fn an_error_says_the_line_and_the_window_goes_on() {
    let source = "local w = clareza.open{}
        function w.mousepressed()
          local t
          print(t.x)
        end
        function w.keypressed() while true do end end
        function w.wheelmoved() coroutine.yield(1) end
        function w.textinput() clareza.graphics.line(1, 2, 3, 4) end
        function w.draw() clareza.graphics.rectangle('full', 1, 1, 1, 1) end
        function w.action(name, value, values) print(name, value, values.a, w.values.a) end";
    let said = after_all(
        source,
        vec![
            input(1, "mousepressed", &[]),
            input(2, "keypressed", &[]),
            input(3, "wheelmoved", &[]),
            input(4, "textinput", &[]),
            input(5, "frame", &[]),
            input(6, "action", &[json!("go"), json!(7), json!({ "a": 1 })]),
        ],
    );
    let turns = turns(&said);
    let why = |i: usize| turns[i].1.clone().unwrap();
    assert!(why(0).starts_with("line 4: "), "{}", why(0));
    assert!(why(1).starts_with("line 6: ") && why(1).contains("limit"));
    assert!(why(2).contains("coroutine.yield"));
    assert!(
        why(3).starts_with("line 8: ") && why(3).contains("draw"),
        "{}",
        why(3)
    );
    assert!(
        why(4).starts_with("line 9: ") && why(4).contains("fill"),
        "{}",
        why(4)
    );
    assert_eq!(turns[5], (6, None));
    assert_eq!(printed(&said), ["go\t7\t1\t1"]);
    // Nothing of a drawing that failed.
    assert!(!said.iter().any(|e| matches!(e, Event::Frame { .. })));
}

#[test]
fn it_ends_when_the_last_window_closes() {
    let source = "local w = clareza.open{ quit = function() print('bye') end }";
    let said = after_all(source, vec![input(1, "quit", &[]), input(2, "frame", &[])]);
    assert_eq!(printed(&said), ["bye"]);
    assert_eq!(turns(&said), [(1, None)]);
}

#[test]
fn too_much_to_draw_is_an_error() {
    let source = "local w = clareza.open{}
        function w.draw()
          for i = 1, 60000 do clareza.graphics.circle('fill', i, i, 1) end
        end";
    let mut one = input(1, "frame", &[]);
    if let ToScript::Input(i) = &mut one {
        i.time = Duration::from_secs(30);
    }
    let said = after_all(source, vec![one]);
    assert!(turns(&said)[0].1.as_ref().unwrap().contains("too much"));
}

#[test]
fn fonts_measure_and_break_lines() {
    let source = "local w = clareza.open{}
        function w.keypressed()
          local font = clareza.graphics.newFont(20)
          local widest, lines = font:getWrap('one two three', 60)
          print(font:getWidth('abc'), font:getHeight(), widest, #lines, lines[1])
          print(clareza.mouse.getX(), clareza.mouse.isDown(1), clareza.keyboard.isDown('b', 'a'))
        end";
    let said = after_all(source, vec![input(1, "keypressed", &[])]);
    assert_eq!(turns(&said), [(1, None)]);
    assert_eq!(printed(&said), ["21\t20\t49\t2\tone two", "3\ttrue\ttrue"]);
}

#[test]
fn what_goes_over_the_model_is_asked_of_the_program() {
    let said = after_all(
        "local w = clareza.open{}
         local ok, why = pcall(w.pick, w, { what = 'point' })
         print(ok, why)
         function w.picked(hit) print(hit and hit.item or 'gave up') end
         w:pick{ what = 'item' }
         w:draw_3d{ { point = { 1, 2, 3 } } }
         w:draw_3d()",
        vec![
            input(1, "picked", &[json!({ "item": 7 })]),
            input(2, "picked", &[]),
        ],
    );
    let asked = said.iter().filter_map(|e| match e {
        Event::Call { args, .. } => Some(args),
        _ => None,
    });
    let asked: Vec<_> = asked.skip(1).collect();
    assert_eq!(
        *asked[0],
        json!({ "do": "pick", "window": 1, "what": "item" })
    );
    assert_eq!(asked[1]["items"], json!([{ "point": [1, 2, 3] }]));
    assert_eq!(asked[2].get("items"), None);
    let refused = format!("false\t{}", t!("live-picked"));
    assert_eq!(printed(&said), [refused.as_str(), "7", "gave up"]);
}

#[test]
fn an_image_goes_where_the_drawing_says() {
    let said = after_all(
        "local w = clareza.open{}
         local g = clareza.graphics
         function w.draw()
           local map = g.newImage('map.png')
           assert(map == g.newImage('map.png') and map:getWidth() == 1)
           g.translate(10, 20)
           g.draw(map, 0, 0, math.pi / 2, 4, 2)
           local ok, why = pcall(g.draw, 'map.png', 0, 0)
           print(ok, why)
         end",
        vec![input(1, "frame", &[])],
    );
    let [Op::Image { file, corners, .. }] = frame(&said) else {
        panic!("{said:?}", said = frame(&said));
    };
    assert_eq!(file, "map.png");
    let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-3;
    let expected = [[10.0, 20.0], [10.0, 24.0], [6.0, 24.0], [6.0, 20.0]];
    assert!((0..4).all(|i| near(corners[i], expected[i])), "{corners:?}");
    assert_eq!(printed(&said), [format!("false\t{}", t!("live-image"))]);
}

#[test]
fn drawings_that_wait_do_not_mix() {
    let at = |turn, window, what| match input(turn, what, &[]) {
        ToScript::Input(mut i) => {
            i.window = window;
            ToScript::Input(i)
        }
        other => other,
    };
    let source = "for x, name in ipairs{ 'A', 'B' } do
          local w, g = clareza.open{ title = name }, clareza.graphics
          function w.draw()
            g.setColor(x - 1, 0, 0)
            g.translate(x * 10, 0)
            g.print(name .. 1, 0, 0)
            clareza.ask{}
            g.print(name .. 2, 0, 0)
          end
          function w.keypressed() print(pcall(g.print, 'out', 0, 0)) end
        end";
    let said = after_all(
        source,
        vec![at(1, 1, "frame"), at(2, 2, "frame"), at(3, 2, "keypressed")],
    );
    let mut frames = BTreeMap::new();
    for e in &said {
        if let Event::Frame { window, ops } = e {
            let of = |o: &Op| match o {
                Op::Text {
                    at, text, color, ..
                } => (text.text.clone(), at[0], color[0]),
                other => panic!("{other:?}"),
            };
            frames.insert(*window, ops.iter().map(of).collect::<Vec<_>>());
        }
    }
    let of = |name: &str, x, red| [1, 2].map(|i| (format!("{name}{i}"), x, red));
    assert_eq!(frames[&1], of("A", 10.0, 0));
    assert_eq!(frames[&2], of("B", 20.0, 255));
    // In the middle of the two, an event still cannot draw.
    assert_eq!(
        printed(&said),
        [format!("false\t{}", t!("live-only-draws"))]
    );
    assert!(turns(&said).iter().all(|(_, error)| error.is_none()));
}

#[test]
fn a_text_too_big_to_measure_is_an_error() {
    let source = "local w = clareza.open{}
        function w.keypressed()
          print(pcall(function() clareza.graphics.newFont(9):getWidth(('a'):rep(300000)) end))
        end";
    let said = after_all(source, vec![input(1, "keypressed", &[])]);
    let said = printed(&said)[0];
    assert!(
        said.starts_with("false") && said.contains(t!("live-too-much")),
        "{said}"
    );
}
