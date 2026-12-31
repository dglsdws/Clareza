use std::cell::RefCell;

use serde_json::json;

use super::*;

#[derive(Default)]
struct Notes {
    printed: RefCell<Vec<String>>,
    asked: RefCell<Vec<(String, Value)>>,
}

impl Outside for Notes {
    fn tell(&self, event: &Event) -> Result<(), String> {
        if let Event::Print(line) = event {
            self.printed.borrow_mut().push(line.clone());
        }
        Ok(())
    }

    fn number(&self) -> u64 {
        0
    }

    fn wait(&self, _: u64) -> Reply {
        Err("nobody answers".into())
    }

    fn next(&self) -> Option<ToScript> {
        None
    }

    fn stopped(&self) -> u64 {
        0
    }

    fn call(&self, _: u64, name: &str, args: Value) -> Reply {
        self.asked.borrow_mut().push((name.to_owned(), args));
        match name {
            "falha" => Err("o modelo não está aberto".to_owned()),
            "demora" => {
                std::thread::sleep(Duration::from_millis(400));
                Ok(Value::Null)
            }
            _ => Ok(json!({"itens": [], "nomes": ["a", "b"], "empty": null})),
        }
    }

    fn file(&self, path: &str) -> Text {
        self.asked.borrow_mut().push((path.to_owned(), Value::Null));
        let long = format!("{}/longo.lua", "pasta".repeat(20));
        let text = match path {
            "lib/init.lua" => "return { de = ..., core = require(... .. '.core') }",
            "lib/core.lua" => "return 'core'",
            "comum/textos.lua" => "vezes = (vezes or 0) + 1\nreturn { nome = 'Porta', veio = ... }",
            "nada.lua" => "",
            "a.lua" => "local b = require('b') return b",
            "b.lua" => "local a = require('a') return a",
            "volta.lua" => "return require('principal')",
            "torto.lua" => "local x = 1\nif x then",
            "falha.lua" => "local t\n\nfunction quebra() return t.x end\nreturn quebra",
            "fundo.lua" => "local x = string.rep()",
            "demora.lua" => "while true do end",
            "espera.lua" => "coroutine.yield('meio') return 'fim'",
            path if path == long => "\nerror('longe')",
            _ => return Err(format!("{path} não existe")),
        };
        Ok(text.to_owned())
    }
}

const SMALL: Limits = Limits {
    time: Duration::from_millis(300),
    memory: 32 * 1024 * 1024,
};

fn with(source: &str, limits: Limits) -> (Result<Value, ScriptError>, usize, Rc<Notes>) {
    let notes = Rc::new(Notes::default());
    let functions = ["busca", "falha", "demora"].map(str::to_owned);
    let args = json!({"nome": "Porta", "lista": [1, 2]});
    let job = Job {
        source: source.to_owned(),
        file: Some("principal.lua".into()),
        args,
        functions: functions.into(),
        limits,
        language: "en".into(),
    };
    let ran = run(&job, notes.clone());
    assert!(ran.live.is_none());
    (ran.result, ran.omitted, notes)
}

fn value(source: &str) -> Value {
    with(source, Limits::default()).0.unwrap()
}

fn error(source: &str) -> ScriptError {
    (with(source, SMALL).0).expect_err(source)
}

/// Everything reachable from `_G`, so that a new Lua version brings nothing in
/// without someone noticing.
#[test]
fn only_what_is_on_the_list_exists() {
    let found = value(
        "local out = {}
         for name, item in pairs(_G) do
           out[#out + 1] = name
           if type(item) == 'table' and name ~= '_G' and name ~= 'clareza' then
             for inner in pairs(item) do out[#out + 1] = name .. '.' .. inner end
           end
         end
         table.sort(out)
         return out",
    );
    let mut expected = vec!["clareza".to_owned()];
    for (library, names) in ALLOWED {
        for name in *names {
            expected.push(match *library {
                "" => (*name).to_owned(),
                library => format!("{library}.{name}"),
            });
        }
    }
    expected.sort();
    assert_eq!(found, json!(expected));
}

#[test]
fn the_doors_are_closed() {
    for name in [
        "io",
        "os.execute",
        "os.exit",
        "os.getenv",
        "os.remove",
        "os.rename",
        "os.setlocale",
        "os.tmpname",
        "package.loadlib",
        "package.cpath",
        "package.searchers",
        "debug",
        "dofile",
        "loadfile",
        "loadstring",
        "warn",
        "string.dump",
        "('').dump",
        "getmetatable('').__index.dump",
    ] {
        assert_eq!(value(&format!("return {name} == nil")), true, "{name}");
    }
}

#[test]
fn reachable_metatables_lead_to_nothing_outside_the_list() {
    // The only metatable that comes ready-made is that of strings.
    let found = value(
        "local out = {}
         for k in pairs(getmetatable('')) do out[#out + 1] = k end
         table.sort(out)
         local others = getmetatable(1) or getmetatable(print) or getmetatable(_G)
           or getmetatable(clareza) or getmetatable(clareza.busca) or getmetatable(clareza.null)
         return { keys = out, same = getmetatable('').__index == string, others = others == nil }",
    );
    assert_eq!(found["same"], true);
    assert_eq!(found["others"], true);
    for key in found["keys"].as_array().unwrap() {
        let key = key.as_str().unwrap();
        assert!(key.starts_with("__"), "{key}");
    }
}

#[test]
fn another_file_runs_once_and_gives_what_it_returned() {
    let (result, _, notes) = with(
        "local a, b = require('comum.textos'), require('comum/textos')
         return { a.nome, a == b, vezes, a.veio, require('nada'), select('#', require('nada')) }",
        Limits::default(),
    );
    assert_eq!(
        result.unwrap(),
        json!(["Porta", true, 1, "comum.textos", true, 1])
    );
    assert_eq!(notes.asked.borrow().len(), 2);
    // It may stop halfway, like any function.
    let out = value(
        "local c = coroutine.wrap(function() return require('espera') end)
         return { c(), c() }",
    );
    assert_eq!(out, json!(["meio", "fim"]));
}

#[test]
fn text_can_become_a_function_but_compiled_code_cannot() {
    let source = "local double = load('local x = ... return x * 2')
        local env = { y = 5 }
        local parts = { 'return ', 'y', '' }
        local pieces = load(function() return table.remove(parts, 1) end, 'p', 't', env)
        local none, why = load('return +')
        local code = '\\27Lua' .. string.char(0x54, 0, 0x19, 0x93)
        return { double(4), pieces(), none == nil, why ~= nil, load(code) == nil, load(code, 'x', 'b') == nil }";
    assert_eq!(value(source), json!([8, 5, true, true, true, true]));
}

#[test]
fn libraries_find_what_they_expect_from_lua() {
    let source = "package.loaded.mine = { 'own' }
        return { require('math') == math, require('mine')[1], type(os.time()) == 'number',
          os.date('!%Y', 0), type(collectgarbage('count')) == 'number',
          package.loaded['comum.textos'] == nil and require('comum.textos') == package.loaded['comum.textos'] }";
    assert_eq!(
        value(source),
        json!([true, "own", true, "1970", true, true])
    );
}

#[test]
fn a_library_can_be_a_folder() {
    let lib = value("return require('lib')");
    assert_eq!(lib, json!({ "de": "lib", "core": "core" }));
    let e = error("require('nada.disso')");
    assert!(e.message.contains("nada/disso.lua"), "{e}");
}

#[test]
fn an_error_in_another_file_says_which_one() {
    let at = |e: &ScriptError| (e.file.clone(), e.line);
    let file = |name: &str| Some(name.to_owned());
    let e = error("require('comum.textos')\nrequire('falha')()");
    assert_eq!(at(&e), (file("falha.lua"), Some(3)), "{e}");
    assert!(e.to_string().starts_with("falha.lua, line 3: "), "{e}");
    let e = error("\nrequire('torto')");
    assert_eq!(at(&e), (file("torto.lua"), Some(2)), "{e}");
    let e = error("\nrequire('fundo')");
    assert_eq!(at(&e), (file("fundo.lua"), Some(1)), "{e}");
    let e = error("\nrequire('demora')");
    assert_eq!(e.kind, ErrorKind::Time);
    assert_eq!(at(&e), (file("demora.lua"), Some(1)), "{e}");
    let folder = "pasta".repeat(20);
    let e = error(&format!("require('{folder}.longo')"));
    let whole = format!("{folder}/longo.lua");
    assert_eq!(at(&e), (Some(whole), Some(2)), "{e}");
    assert_eq!(e.message, "longe");
    // The mistake is in who asked.
    let e = error("\nrequire('some')");
    assert_eq!(
        (at(&e), &*e.message),
        ((None, Some(2)), "some.lua não existe")
    );
    let e = error("\nrequire{}");
    assert_eq!(at(&e), (None, Some(2)), "{e}");
}

#[test]
fn files_that_call_each_other_are_an_error() {
    let e = error("require('a')");
    assert!(e.message.contains("a.lua → b.lua → a.lua"), "{e}");
    assert_eq!((e.file.as_deref(), e.line), (Some("b.lua"), Some(1)));
    let e = error("require('volta')");
    let circle = "principal.lua → volta.lua → principal.lua";
    assert!(e.message.contains(circle), "{e}");
}

/// The one that failed is not taken for one that is still running.
#[test]
fn a_file_that_failed_can_be_called_again() {
    let out = value(
        "local _, one = pcall(require, 'fundo')
         local _, two = pcall(require, 'fundo')
         local _, three = pcall(require, 'torto')
         local _, four = pcall(require, 'torto')
         return { one == two, three == four, three }",
    );
    assert_eq!(out[0], true);
    assert_eq!(out[1], true);
    assert!(
        out[2].as_str().unwrap().starts_with("torto.lua:2:"),
        "{out}"
    );
}

#[test]
fn compiled_code_is_refused() {
    let e = error("\u{1b}Lua\u{54}");
    assert_eq!(e.kind, ErrorKind::Syntax, "{e}");
}

#[test]
fn going_over_the_time_tells_the_line() {
    let e = error("local n = 0\nwhile true do\n  n = n + 1\nend");
    assert_eq!(e.kind, ErrorKind::Time);
    assert!(matches!(e.line, Some(2 | 3)), "{e}");
    assert!(e.message.contains("0.3 s"), "{e}");
}

/// A script that repeats `pcall` forever escapes this, and only terminating the
/// process stops it: see the command line's `tests/script.rs`.
#[test]
fn the_time_limit_holds_inside_coroutines_and_pcall() {
    for source in [
        "coroutine.wrap(function() while true do end end)()",
        "local ok, e = pcall(function() while true do end end) error(e, 0)",
    ] {
        assert_eq!(error(source).kind, ErrorKind::Time, "{source}");
    }
}

#[test]
fn going_over_the_memory_is_an_error() {
    for source in [
        "return #string.rep('x', 1 << 40)",
        "local t = {} for i = 1, 1e9 do t[i] = 'texto ' .. i end",
        "local s = 'x' while true do s = s .. s end",
    ] {
        let limits = Limits {
            time: Duration::from_secs(20),
            ..SMALL
        };
        let e = with(source, limits).0.unwrap_err();
        assert_ne!(e.kind, ErrorKind::Time, "{source}: {e}");
        assert!(
            e.kind == ErrorKind::Memory || e.message.contains("too large"),
            "{source}: {e}"
        );
    }
}

#[test]
fn endless_recursion_is_an_error() {
    let source = "local function f() return 1 + f() end\nreturn f()";
    let e = with(source, Limits::default()).0.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Runtime);
    assert!(e.message.contains("stack overflow"), "{e}");
}

#[test]
fn errors_bring_the_line_without_the_rest() {
    let e = error("local a\n\nreturn a.b");
    assert_eq!((e.kind, e.line), (ErrorKind::Runtime, Some(3)));
    assert!(!e.message.contains("traceback"), "{e}");
    assert!(!e.message.contains("script:"), "{e}");
    let e = error("local x = 1\nif x then");
    assert_eq!((e.kind, e.line), (ErrorKind::Syntax, Some(2)));
    let e = error("\n\nerror('faltou o nome')");
    assert_eq!((e.line, e.message.as_str()), (Some(3), "faltou o nome"));
    let e = error("local a = {}\nfor _, x in ipairs(a.itens) do\n  print(x)\nend");
    assert_eq!((e.kind, e.line), (ErrorKind::Runtime, Some(2)), "{e}");
}

#[test]
fn program_functions_answer_or_fail_at_the_line_of_the_caller() {
    let (result, _, notes) = with(
        "local r = clareza.busca{ classe = 'IfcDoor', limite = 10 / 2 }
         return { #r.nomes, r.vazio == nil, r }",
        Limits::default(),
    );
    assert_eq!(
        result.unwrap(),
        json!([2, true, {"itens": [], "nomes": ["a", "b"]}])
    );
    assert_eq!(
        *notes.asked.borrow(),
        [(
            "busca".to_owned(),
            json!({"classe": "IfcDoor", "limite": 5})
        )]
    );
    let e = error("\nlocal r = clareza.falha{}\nreturn 1");
    assert_eq!(
        (e.line, e.message.as_str()),
        (Some(2), "o modelo não está aberto")
    );
    // Whoever handles the error receives only the text.
    let caught = value("local ok, e = pcall(clareza.falha, {}) return { ok, e }");
    assert_eq!(caught, json!([false, "o modelo não está aberto"]));
}

#[test]
fn waiting_for_the_program_does_not_use_up_the_time() {
    let (result, _, _) = with("clareza.demora() clareza.demora() return 'fim'", SMALL);
    assert_eq!(result.unwrap(), "fim");
}

#[test]
fn arguments_arrive_in_clareza_args() {
    assert_eq!(
        value("return clareza.args.nome .. #clareza.args.lista"),
        json!("Porta2")
    );
    assert_eq!(
        value("return clareza.args"),
        json!({"nome": "Porta", "lista": [1, 2]})
    );
}

#[test]
fn days_between_dates_are_counted() {
    let found = value(
        "return { clareza.days('2026-01-01', '2026-01-31'), clareza.days('2026-03-01T10:00:00', '28/02/2026'),
                  clareza.days(clareza.today(), clareza.now()), #clareza.now() }",
    );
    assert_eq!(found, json!([30, -1, 0, 19]));
    let e = error("local x\nlocal d = clareza.days('ontem', '2026-01-01')");
    assert!(e.message.contains("is not a date"), "{e}");
    assert_eq!(e.line, Some(2));
}

#[test]
fn a_wrong_name_is_named_in_the_error() {
    assert_eq!(value("return getmetatable(clareza)"), false);
    error("setmetatable(clareza, {})");
    let e = error("local x\nclareza.fnd{ text = 'a' }");
    assert_eq!(
        (e.message.as_str(), e.line),
        ("clareza.fnd does not exist", Some(2))
    );
}

#[test]
fn print_shows_what_is_in_a_table() {
    let (_, _, notes) = with(
        "print({ 1, 'a' }, { nome = 'P1' })
         print(setmetatable({}, { __tostring = function() return 'meu' end }))
         local t = {} t.t = t print(t)",
        Limits::default(),
    );
    let lines = notes.printed.borrow();
    assert_eq!(lines[..2], ["[1,\"a\"]\t{\"nome\":\"P1\"}", "meu"]);
    assert!(lines[2].starts_with("table:"), "{}", lines[2]);
}

#[test]
fn values_come_out_as_json() {
    assert_eq!(value(""), Value::Null);
    assert_eq!(
        value("return { a = 1.5, b = 'é', c = true, d = {}, e = { clareza.null, 2 }, [7] = 0 }"),
        json!({"a": 1.5, "b": "é", "c": true, "d": {}, "e": [null, 2], "7": 0})
    );
}

#[test]
fn an_empty_answer_is_nil() {
    assert_eq!(
        value(
            "local r = clareza.demora{} return { r == nil, not r, select('#', clareza.demora{}) }"
        ),
        json!([true, true, 1])
    );
}

#[test]
fn what_does_not_become_json_is_an_error() {
    for source in [
        "return print",
        "return 0/0",
        "return { [1.5] = 1 }",
        "local t = {} t.t = t return t",
    ] {
        assert_eq!(error(source).kind, ErrorKind::Runtime, "{source}");
    }
}

#[test]
fn a_small_table_does_not_become_a_giant_json() {
    let limits = Limits {
        time: Duration::from_secs(20),
        ..SMALL
    };
    let e = with(
        "local t = { string.rep('x', 1000) } for i = 1, 50 do t = { t, t } end return t",
        limits,
    )
    .0
    .unwrap_err();
    assert!(e.message.contains("too large"), "{e}");
}

#[test]
fn print_has_a_ceiling_and_counts_what_was_left_out() {
    let (_, omitted, notes) = with("print('a', 1, nil, 2.5)", Limits::default());
    assert_eq!(*notes.printed.borrow(), ["a\t1\tnil\t2.5"]);
    assert_eq!(omitted, 0);
    let (_, omitted, notes) = with("for i = 1, 10500 do print(i) end", Limits::default());
    assert_eq!((notes.printed.borrow().len(), omitted), (MAX_LINES, 500));
    // A `__tostring` that also prints is counted like the others.
    let (_, omitted, notes) = with(
        "local big = string.rep('x', 200000)
         local t = setmetatable({}, { __tostring = function()
           for i = 1, 10 do print(big) end
           return ''
         end })
         for i = 1, 5 do print(t) end",
        Limits::default(),
    );
    let bytes: usize = notes.printed.borrow().iter().map(String::len).sum();
    assert!(bytes <= MAX_OUTPUT && omitted >= 45, "{bytes} {omitted}");
    let (_, omitted, notes) = with(
        "local s = string.rep('x', 600 * 1024) print(s) print(s) print('cabe')",
        Limits::default(),
    );
    assert_eq!((notes.printed.borrow().len(), omitted), (2, 1));
}

#[test]
fn a_table_with_gaps_or_names_loses_nothing() {
    assert_eq!(value("return {'a', 'b'}"), json!(["a", "b"]));
    assert_eq!(value("return {nil, 'a', x = 1}"), json!({"2": "a", "x": 1}));
    assert_eq!(value("return {'a', x = 1}"), json!({"1": "a", "x": 1}));
}

#[test]
fn json_goes_to_a_table_and_back() {
    let out = value(
        r#"local t = clareza.json.decode('{"a": [1, null, 2.5], "b": {"c": "ã"}, "d": null}')
        assert(t.a[2] == clareza.null and t.d == nil and #t.a == 3)
        local empty = clareza.json.decode('[]')
        return { t.b.c, clareza.json.encode(t.a), clareza.json.encode(empty),
          clareza.json.encode({ x = 1 }, true) }"#,
    );
    assert_eq!(out, json!(["ã", "[1,null,2.5]", "[]", "{\n  \"x\": 1\n}"]));
    let failed = |source: &str| with(source, SMALL).0.unwrap_err();
    let e = failed("local a = 1\nclareza.json.decode('{')");
    assert_eq!(e.line, Some(2));
    assert_eq!(failed("\n\nclareza.json.encode(print)").line, Some(3));
    let deep = failed("clareza.json.decode(string.rep('[', 100000))");
    assert_eq!(deep.kind, ErrorKind::Runtime);
}
