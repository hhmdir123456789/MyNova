//! 离线模板生成器：不联网、不调用 LLM，按关键词生成单文件 HTML 应用。

pub struct GeneratedApp {
    pub kind: String,
    pub html: String,
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const LEDGER_HTML: &str = include_str!("../../../examples/ledger.html");

const TODO_TPL: &str = r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>待办清单 · MyNova</title>
<style>
body{margin:0;font-family:system-ui,"Microsoft YaHei",sans-serif;background:#f3f5f9;color:#1e293b}
header{background:linear-gradient(135deg,#1e3a8a,#2563eb);color:#fff;padding:18px 20px}header h1{margin:0;font-size:19px}
main{max-width:760px;margin:0 auto;padding:16px}.card{background:#fff;border:1px solid #e2e8f0;border-radius:12px;padding:14px;margin-bottom:14px}
.row{display:flex;gap:8px}input,button{font:inherit;border-radius:8px;border:1px solid #e2e8f0;padding:9px 11px}
input{flex:1;min-width:0}button{background:#2563eb;color:#fff;border-color:#2563eb;cursor:pointer}
ul{list-style:none;padding:0;margin:0}li{display:flex;align-items:center;gap:10px;padding:10px 4px;border-bottom:1px solid #eef2f7}
li.done span{text-decoration:line-through;color:#94a3b8}li span{flex:1;word-break:break-word}
.mini{background:#fee2e2;color:#dc2626;border:none;padding:5px 9px;font-size:12px}
.hint{color:#64748b;font-size:12px;margin-top:8px}
</style></head><body>
<header><h1>待办清单</h1></header>
<main>
<div class="card"><div class="row"><input id="text" placeholder="添加一条待办…" onkeydown="if(event.key==='Enter')add()"><button onclick="add()">添加</button></div>
<div class="hint">数据保存在本机浏览器 localStorage</div></div>
<div class="card"><ul id="list"></ul><div id="empty" class="hint">还没有待办</div></div>
</main><script>
const KEY='mynova_todo_v1';let items=[];
try{items=JSON.parse(localStorage.getItem(KEY)||'[]')}catch(e){}
function save(){localStorage.setItem(KEY,JSON.stringify(items));render()}
function add(){const el=document.getElementById('text');const t=el.value.trim();if(!t)return;items.unshift({id:Date.now()+Math.random(),text:t,done:false});el.value='';save()}
function toggle(id){const it=items.find(x=>String(x.id)===String(id));if(it){it.done=!it.done;save()}}
function del(id){items=items.filter(x=>String(x.id)!==String(id));save()}
function esc(s){return String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
function render(){document.getElementById('list').innerHTML=items.map(it=>`<li class="${it.done?'done':''}"><input type="checkbox" ${it.done?'checked':''} onchange="toggle('${it.id}')"><span>${esc(it.text)}</span><button class="mini" onclick="del('${it.id}')">删除</button></li>`).join('');document.getElementById('empty').style.display=items.length?'none':'block'}
render();
</script></body></html>
"#;

const NOTE_TPL: &str = r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>笔记 · MyNova</title>
<style>
body{margin:0;font-family:system-ui,"Microsoft YaHei",sans-serif;background:#f3f5f9;color:#1e293b}
header{background:linear-gradient(135deg,#1e3a8a,#2563eb);color:#fff;padding:18px 20px}header h1{margin:0;font-size:19px}
main{max-width:860px;margin:0 auto;padding:16px}.card{background:#fff;border:1px solid #e2e8f0;border-radius:12px;padding:14px;margin-bottom:14px}
input,textarea{width:100%;box-sizing:border-box;font:inherit;border:1px solid #e2e8f0;border-radius:8px;padding:9px 11px;margin-bottom:8px}
textarea{min-height:220px;resize:vertical;font-family:ui-monospace,Consolas,monospace;line-height:1.6}
button{background:#2563eb;color:#fff;border:none;border-radius:8px;padding:9px 14px;cursor:pointer;font:inherit}
.hint{color:#64748b;font-size:12px}select{width:100%;padding:8px;border-radius:8px;border:1px solid #e2e8f0;font:inherit;margin-bottom:8px}
</style></head><body>
<header><h1>笔记</h1></header>
<main>
<div class="card"><select id="sel" onchange="pick()"></select><input id="title" placeholder="标题"><textarea id="body" placeholder="内容…"></textarea>
<button onclick="saveNote()">保存笔记</button> <button onclick="newNote()">新建</button>
<div class="hint">自动保存在本机浏览器 localStorage</div></div>
</main><script>
const KEY='mynova_notes_v1';let notes=[];let current=null;
try{notes=JSON.parse(localStorage.getItem(KEY)||'[]')}catch(e){}
function persist(){localStorage.setItem(KEY,JSON.stringify(notes))}
function renderList(){const sel=document.getElementById('sel');sel.innerHTML=notes.map(n=>`<option value="${n.id}">${esc(n.title||'无标题')}</option>`).join('');if(current!==null)sel.value=current}
function pick(){current=document.getElementById('sel').value;const n=notes.find(x=>String(x.id)===String(current));if(n){document.getElementById('title').value=n.title;document.getElementById('body').value=n.body}}
function saveNote(){if(current===null)return;const n=notes.find(x=>String(x.id)===String(current));if(!n)return;n.title=document.getElementById('title').value;n.body=document.getElementById('body').value;persist();renderList()}
function newNote(){const n={id:Date.now()+Math.random(),title:'',body:''};notes.unshift(n);current=String(n.id);persist();renderList();pick()}
function esc(s){return String(s==null?'':s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
if(!notes.length)newNote();else{current=String(notes[0].id);renderList();pick()}
</script></body></html>
"#;

const CALC_TPL: &str = r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>计算器 · MyNova</title>
<style>
body{margin:0;font-family:system-ui,"Microsoft YaHei",sans-serif;background:#0f1115;color:#e6eaf2;display:grid;place-items:center;min-height:100vh}
.calc{width:min(94vw,360px);background:#171b24;border:1px solid #2a3243;border-radius:18px;padding:14px}
.screen{background:#0b0e14;border-radius:12px;padding:16px;text-align:right;border:1px solid #2a3243;margin-bottom:12px}
.screen .expr{color:#8b96aa;font-size:12px;min-height:16px;word-break:break-all}.screen .out{font-size:30px;font-weight:700;word-break:break-all}
.grid{display:grid;grid-template-columns:repeat(4,1fr);gap:8px}
button{font:inherit;font-size:18px;padding:14px 0;border-radius:12px;border:1px solid #2a3243;background:#1d2330;color:#e6eaf2;cursor:pointer}
button.op{background:#202a3d;color:#60a5fa}button.eq{background:#2563eb;border-color:#2563eb;color:#fff}button.clear{color:#f87171}
</style></head><body><div class="calc">
<div class="screen"><div id="expr" class="expr"></div><div id="out" class="out">0</div></div>
<div class="grid">
<button class="clear" onclick="clearAll()">C</button><button class="op" onclick="op('(')">(</button><button class="op" onclick="op(')')">)</button><button class="op" onclick="back()">⌫</button>
<button onclick="num('7')">7</button><button onclick="num('8')">8</button><button onclick="num('9')">9</button><button class="op" onclick="op('/')">÷</button>
<button onclick="num('4')">4</button><button onclick="num('5')">5</button><button onclick="num('6')">6</button><button class="op" onclick="op('*')">×</button>
<button onclick="num('1')">1</button><button onclick="num('2')">2</button><button onclick="num('3')">3</button><button class="op" onclick="op('-')">−</button>
<button onclick="num('0')">0</button><button onclick="num('.')">.</button><button class="eq" onclick="eq()">=</button><button class="op" onclick="op('+')">+</button>
</div></div><script>
let expr='';
try{expr=localStorage.getItem('mynova_calc_v1')||''}catch(e){}
function show(v){document.getElementById('expr').textContent=expr;document.getElementById('out').textContent=v;try{localStorage.setItem('mynova_calc_v1',expr)}catch(e){}}
function num(n){expr+=n;show(expr)}
function op(o){expr+=o;show(expr)}
function back(){expr=expr.slice(0,-1);show(expr||'0')}
function clearAll(){expr='';show('0')}
function eq(){if(!expr)return;try{if(!/^[0-9+\-*/(). ]+$/.test(expr))throw new Error();const r=Function('return('+expr+')')();expr=String(r);show(expr)}catch(e){show('错误')}}
show('0');
</script></body></html>
"#;

const INVENTORY_TPL: &str = r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>库存管理 · MyNova</title><style>
body{margin:0;font-family:system-ui,"Microsoft YaHei",sans-serif;background:#f3f5f9;color:#1e293b}
header{background:linear-gradient(135deg,#1e3a8a,#2563eb);color:#fff;padding:18px 20px}header h1{margin:0;font-size:19px}
main{max-width:900px;margin:0 auto;padding:16px}.card{background:#fff;border:1px solid #e2e8f0;border-radius:12px;padding:14px;margin-bottom:14px}
.row{display:flex;gap:8px;flex-wrap:wrap}input,button{font:inherit;border-radius:8px;border:1px solid #e2e8f0;padding:8px 10px}input{min-width:0;flex:1}
button{background:#2563eb;color:#fff;border-color:#2563eb;cursor:pointer}table{width:100%;border-collapse:collapse}th,td{padding:8px;border-bottom:1px solid #eef2f7;text-align:left}
.num{text-align:right}.mini{background:#fee2e2;color:#dc2626;border:none;padding:4px 9px;font-size:12px}.hint{color:#64748b;font-size:12px}
</style></head><body><header><h1>库存管理</h1></header><main>
<div class="card"><div class="row"><input id="name" placeholder="品名"><input id="qty" type="number" placeholder="数量" style="max-width:90px"><input id="price" type="number" step="0.01" placeholder="单价" style="max-width:100px"><button onclick="add()">入库</button></div><div class="hint">数据保存在本机浏览器 localStorage</div></div>
<div class="card"><table><thead><tr><th>品名</th><th class="num">数量</th><th class="num">单价</th><th class="num">金额</th><th></th></tr></thead><tbody id="list"></tbody><tfoot><tr><th>库存总值</th><th colspan="2"></th><th class="num" id="total">¥0.00</th><th></th></tr></tfoot></table><div id="empty" class="hint">暂无库存</div></div>
</main><script>
const KEY='mynova_inventory_v1';let items=[];try{items=JSON.parse(localStorage.getItem(KEY)||'[]')}catch(e){}
function save(){localStorage.setItem(KEY,JSON.stringify(items));render()}
function add(){const n=document.getElementById('name').value.trim(),q=Number(document.getElementById('qty').value),p=Number(document.getElementById('price').value);if(!n||q<0||p<0||!q||!p)return alert('请填写完整');items.push({id:Date.now()+Math.random(),name:n,qty:q,price:p});['name','qty','price'].forEach(id=>document.getElementById(id).value='');save()}
function del(id){items=items.filter(x=>String(x.id)!==String(id));save()}
function esc(s){return String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
function render(){let total=0;document.getElementById('list').innerHTML=items.map(it=>{const amt=it.qty*it.price;total+=amt;return `<tr><td>${esc(it.name)}</td><td class="num">${it.qty}</td><td class="num">¥${it.price.toFixed(2)}</td><td class="num">¥${amt.toFixed(2)}</td><td><button class="mini" onclick="del('${it.id}')">删除</button></td></tr>`}).join('');document.getElementById('total').textContent='¥'+total.toFixed(2);document.getElementById('empty').style.display=items.length?'none':'block'}
render();
</script></body></html>
"#;

const INVOICE_TPL: &str = r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>报价单 · MyNova</title><style>
body{margin:0;font-family:system-ui,"Microsoft YaHei",sans-serif;background:#f3f5f9;color:#1e293b}header{background:linear-gradient(135deg,#1e3a8a,#2563eb);color:#fff;padding:18px 20px}header h1{margin:0;font-size:19px}
main{max-width:900px;margin:0 auto;padding:16px}.card{background:#fff;border:1px solid #e2e8f0;border-radius:12px;padding:14px;margin-bottom:14px}
.row{display:flex;gap:8px;flex-wrap:wrap}input,button{font:inherit;border-radius:8px;border:1px solid #e2e8f0;padding:8px 10px}input{min-width:0;flex:1}button{background:#2563eb;color:#fff;border-color:#2563eb;cursor:pointer}
table{width:100%;border-collapse:collapse}th,td{padding:8px;border-bottom:1px solid #eef2f7;text-align:left}.num{text-align:right}.mini{background:#fee2e2;color:#dc2626;border:none;padding:4px 9px;font-size:12px}.hint{color:#64748b;font-size:12px}
@media print{header,.no-print{display:none}body{background:#fff}}
</style></head><body><header><h1>报价单 / 发票</h1></header><main>
<div class="card no-print"><div class="row"><input id="customer" placeholder="客户名称"><input id="date" type="date"><button onclick="print()">打印</button></div></div>
<div class="card no-print"><div class="row"><input id="desc" placeholder="项目/品名"><input id="qty" type="number" placeholder="数量" style="max-width:90px"><input id="price" type="number" step="0.01" placeholder="单价" style="max-width:110px"><button onclick="add()">添加</button></div></div>
<div class="card"><table><thead><tr><th>项目</th><th class="num">数量</th><th class="num">单价</th><th class="num">金额</th><th class="no-print"></th></tr></thead><tbody id="list"></tbody><tfoot><tr><th>合计</th><th colspan="2"></th><th class="num" id="total">¥0.00</th><th class="no-print"></th></tr></tfoot></table><div id="empty" class="hint no-print">暂无项目</div></div>
</main><script>
const KEY='mynova_invoice_v1';let items=[];try{items=JSON.parse(localStorage.getItem(KEY)||'[]')}catch(e){};const d=document.getElementById('date');d.value=new Date().toISOString().slice(0,10);
function save(){localStorage.setItem(KEY,JSON.stringify(items));render()}
function add(){const t=document.getElementById('desc').value.trim(),q=Number(document.getElementById('qty').value),p=Number(document.getElementById('price').value);if(!t||q<=0||p<0)return alert('请填写完整');items.push({id:Date.now()+Math.random(),desc:t,qty:q,price:p});['desc','qty','price'].forEach(id=>document.getElementById(id).value='');save()}
function del(id){items=items.filter(x=>String(x.id)!==String(id));save()}
function esc(s){return String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
function render(){let total=0;document.getElementById('list').innerHTML=items.map(it=>{const amt=it.qty*it.price;total+=amt;return `<tr><td>${esc(it.desc)}</td><td class="num">${it.qty}</td><td class="num">¥${it.price.toFixed(2)}</td><td class="num">¥${amt.toFixed(2)}</td><td class="no-print"><button class="mini" onclick="del('${it.id}')">删除</button></td></tr>`}).join('');document.getElementById('total').textContent='¥'+total.toFixed(2);document.getElementById('empty').style.display=items.length?'none':'block'}
render();
</script></body></html>
"#;

const SURVEY_TPL: &str = r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>问卷报名 · MyNova</title><style>
body{margin:0;font-family:system-ui,"Microsoft YaHei",sans-serif;background:#f3f5f9;color:#1e293b}header{background:linear-gradient(135deg,#1e3a8a,#2563eb);color:#fff;padding:18px 20px}header h1{margin:0;font-size:19px}
main{max-width:760px;margin:0 auto;padding:16px}.card{background:#fff;border:1px solid #e2e8f0;border-radius:12px;padding:14px;margin-bottom:14px}
input,select,textarea{width:100%;box-sizing:border-box;font:inherit;border:1px solid #e2e8f0;border-radius:8px;padding:9px 11px;margin:6px 0}
button{background:#2563eb;color:#fff;border:none;border-radius:8px;padding:9px 14px;cursor:pointer;font:inherit}.hint{color:#64748b;font-size:12px}
ul{padding-left:18px}
</style></head><body><header><h1>问卷 / 报名</h1></header><main>
<div class="card"><input id="name" placeholder="姓名"><input id="contact" placeholder="联系方式"><select id="choice"><option>方案 A</option><option>方案 B</option><option>方案 C</option></select><textarea id="note" rows="3" placeholder="备注"></textarea><button onclick="submit()">提交</button><div class="hint">提交记录保存在本机浏览器 localStorage</div></div>
<div class="card"><h3>已提交（<span id="count">0</span>）</h3><ul id="list"></ul></div>
</main><script>
const KEY='mynova_survey_v1';let rows=[];try{rows=JSON.parse(localStorage.getItem(KEY)||'[]')}catch(e){}
function submit(){const n=document.getElementById('name').value.trim(),c=document.getElementById('contact').value.trim();if(!n||!c)return alert('请填写姓名和联系方式');rows.unshift({id:Date.now()+Math.random(),name:n,contact:c,choice:document.getElementById('choice').value,note:document.getElementById('note').value.trim(),time:new Date().toLocaleString()});localStorage.setItem(KEY,JSON.stringify(rows));['name','contact','note'].forEach(id=>document.getElementById(id).value='');render()}
function del(id){rows=rows.filter(r=>String(r.id)!==String(id));localStorage.setItem(KEY,JSON.stringify(rows));render()}
function esc(s){return String(s==null?'':s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
function render(){document.getElementById('count').textContent=rows.length;document.getElementById('list').innerHTML=rows.map(r=>`<li><b>${esc(r.name)}</b> · ${esc(r.contact)} · ${esc(r.choice)} · ${esc(r.time)} ${r.note?'<br>'+esc(r.note):''} <button onclick="del('${r.id}')">删除</button></li>`).join('')}
render();
</script></body></html>
"#;

fn generic(prompt: &str) -> String {
    let title = if prompt.trim().is_empty() {
        "MyNova App".to_string()
    } else {
        prompt.trim().chars().take(24).collect::<String>()
    };
    let title = esc(&title);
    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title} · MyNova</title>
<style>
body{{margin:0;font-family:system-ui,"Microsoft YaHei",sans-serif;background:#f3f5f9;color:#1e293b}}
header{{background:linear-gradient(135deg,#1e3a8a,#2563eb);color:#fff;padding:18px 20px}}header h1{{margin:0;font-size:19px}}
main{{max-width:860px;margin:0 auto;padding:16px}}.card{{background:#fff;border:1px solid #e2e8f0;border-radius:12px;padding:14px}}
textarea{{width:100%;min-height:260px;box-sizing:border-box;font:inherit;border:1px solid #e2e8f0;border-radius:8px;padding:11px;resize:vertical}}
button{{background:#2563eb;color:#fff;border:none;border-radius:8px;padding:9px 14px;cursor:pointer;font:inherit;margin-top:8px}}
.hint{{color:#64748b;font-size:12px;margin-top:8px}}
</style></head><body>
<header><h1>{title}</h1></header>
<main><div class="card"><textarea id="content" placeholder="在此记录…"></textarea>
<button onclick="save()">保存草稿</button><div class="hint">草稿保存在本机浏览器 localStorage</div></div></main>
<script>
const KEY='mynova_generic_v1';const el=document.getElementById('content');
try{{el.value=localStorage.getItem(KEY)||''}}catch(e){{}}
function save(){{localStorage.setItem(KEY,el.value);alert('已保存')}}
</script></body></html>
"#
    )
}

/// 根据需求关键词选择离线模板；未知需求返回通用单页模板。
pub fn generate(prompt: &str) -> GeneratedApp {
    let lower = prompt.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    if has(&["总账", "工资", "考勤", "收支", "流水", "记账", "账本", "ledger"]) {
        return GeneratedApp {
            kind: "总账管理".to_string(),
            html: LEDGER_HTML.to_string(),
        };
    }
    if has(&["待办", "todo", "任务", "清单"]) {
        return GeneratedApp {
            kind: "待办清单".to_string(),
            html: TODO_TPL.to_string(),
        };
    }
    if has(&["笔记", "note", "记事", "日记"]) {
        return GeneratedApp {
            kind: "笔记".to_string(),
            html: NOTE_TPL.to_string(),
        };
    }
    if has(&["计算器", "calculator", "算账"]) {
        return GeneratedApp {
            kind: "计算器".to_string(),
            html: CALC_TPL.to_string(),
        };
    }
    if has(&["库存", "进销存", "inventory", "仓库"]) {
        return GeneratedApp {
            kind: "库存管理".to_string(),
            html: INVENTORY_TPL.to_string(),
        };
    }
    if has(&["发票", "报价", "invoice", "quote"]) {
        return GeneratedApp {
            kind: "报价单".to_string(),
            html: INVOICE_TPL.to_string(),
        };
    }
    if has(&["问卷", "调查", "报名", "survey"]) {
        return GeneratedApp {
            kind: "问卷报名".to_string(),
            html: SURVEY_TPL.to_string(),
        };
    }
    GeneratedApp {
        kind: "通用页面".to_string(),
        html: generic(prompt),
    }
}

/// 优先使用项目 `.mynova/templates/*.html` 自定义模板：
/// 文件名（不含扩展名）按 `-_. ` 分词，任意一个词出现在需求里即命中。
pub fn custom_template(prompt: &str, root: &std::path::Path) -> Option<GeneratedApp> {
    let dir = root.join(".mynova").join("templates");
    let entries = std::fs::read_dir(&dir).ok()?;
    let lower = prompt.to_lowercase();
    let mut candidates: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("html"))
        .collect();
    candidates.sort();
    for path in candidates {
        let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("");
        let matched = stem
            .split(|ch: char| ch == '-' || ch == '_' || ch == '.' || ch == ' ')
            .filter(|word| word.chars().count() >= 2)
            .any(|word| lower.contains(&word.to_lowercase()));
        if !matched {
            continue;
        }
        let Ok(html) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !html.to_lowercase().contains("<html") && !html.to_lowercase().contains("<!doctype") {
            continue;
        }
        return Some(GeneratedApp {
            kind: format!("自定义模板：{stem}"),
            html,
        });
    }
    None
}

/// 列出内置模板与项目自定义模板名，供 GUI 的“模板列表”命令使用。
pub fn list_templates(root: &std::path::Path) -> (Vec<&'static str>, Vec<String>) {
    let builtin = vec!["总账管理", "待办清单", "笔记", "计算器", "库存管理", "报价单", "问卷报名", "通用页面"];
    let mut custom = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root.join(".mynova").join("templates")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("html") {
                if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                    custom.push(stem.to_string());
                }
            }
        }
    }
    custom.sort();
    (builtin, custom)
}

/// 与 `generate` 相同，但先查项目的 `.mynova/templates/` 自定义模板。
pub fn generate_with_root(prompt: &str, root: &std::path::Path) -> GeneratedApp {
    if let Some(custom) = custom_template(prompt, root) {
        return custom;
    }
    generate(prompt)
}


pub struct HtmlCheck {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl HtmlCheck {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// 静态检查生成/当前 HTML：不执行 JS，只做结构、标签配对与外链风险检查。
pub fn validate_html(html: &str) -> HtmlCheck {
    let text = html.trim();
    let lower = text.to_lowercase();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if text.is_empty() {
        errors.push("内容为空".to_string());
        return HtmlCheck { errors, warnings };
    }
    if !lower.starts_with("<!doctype html") && !lower.starts_with("<html") {
        errors.push("缺少 <!DOCTYPE html> / <html> 开头".to_string());
    }
    if !lower.contains("</html>") {
        errors.push("缺少 </html> 结束标签".to_string());
    }
    if !lower.contains("<title") {
        warnings.push("缺少 <title>".to_string());
    }
    if !lower.contains("name=\"viewport\"") && !lower.contains("name='viewport'") {
        warnings.push("缺少 viewport，手机适配可能不完整".to_string());
    }
    let scripts_open = lower.matches("<script").count();
    let scripts_close = lower.matches("</script>").count();
    if scripts_open != scripts_close {
        errors.push(format!(
            "<script> 数量不匹配：开 {} / 闭 {}",
            scripts_open, scripts_close
        ));
    }
    let styles_open = lower.matches("<style").count();
    let styles_close = lower.matches("</style>").count();
    if styles_open != styles_close {
        errors.push(format!(
            "<style> 数量不匹配：开 {} / 闭 {}",
            styles_open, styles_close
        ));
    }
    for needle in ["src=\"http", "src='http", "href=\"http", "href='http", "src=\"//", "href=\"//"] {
        if lower.contains(needle) {
            warnings.push(format!("发现外链引用（{needle}），离线打开可能缺资源"));
            break;
        }
    }
    if !lower.contains("localstorage") {
        warnings.push("未使用 localStorage，刷新后数据可能丢失".to_string());
    }
    if lower.contains("<body") && !lower.contains("<script") {
        warnings.push("没有 <script>，页面可能是纯静态内容".to_string());
    }
    HtmlCheck { errors, warnings }
}

pub struct SplitFiles {
    pub index: String,
    pub css: String,
    pub js: String,
}

/// 把单文件 HTML 拆成 index.html + style.css + app.js（不修改原文件）。
pub fn split_html(html: &str) -> SplitFiles {
    let mut index = html.to_string();
    let mut css = String::new();
    let mut js = String::new();
    if let Some(start) = index.to_lowercase().find("<style") {
        if let Some(tag_end) = index[start..].find('>') {
            let content_start = start + tag_end + 1;
            if let Some(rel_end) = index[content_start..].to_lowercase().find("</style>") {
                let content_end = content_start + rel_end;
                css = index[content_start..content_end].trim().to_string();
                let replace_end = content_end + "</style>".len();
                index.replace_range(start..replace_end, "<link rel=\"stylesheet\" href=\"style.css\">");
            }
        }
    }
    // 取最后一个内联 <script>；没有 src 的才拆。
    let lower = index.to_lowercase();
    let mut last_script: Option<(usize, usize, usize)> = None;
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find("<script") {
        let start = cursor + rel;
        let Some(tag_rel_end) = lower[start..].find('>') else { break };
        let tag_end = start + tag_rel_end;
        let tag = &lower[start..=tag_end];
        if !tag.contains("src=") {
            if let Some(close_rel) = lower[tag_end..].find("</script>") {
                let close_start = tag_end + close_rel;
                last_script = Some((start, tag_end + 1, close_start));
                cursor = close_start + "</script>".len();
                continue;
            }
        }
        cursor = tag_end + 1;
    }
    if let Some((start, content_start, content_end)) = last_script {
        js = index[content_start..content_end].trim().to_string();
        let replace_end = content_end + "</script>".len();
        index.replace_range(start..replace_end, "<script src=\"app.js\"></script>");
    }
    SplitFiles { index, css, js }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_known_templates() {
        assert_eq!(generate("做一个总账管理，含工资考勤").kind, "总账管理");
        assert_eq!(generate("todo 待办清单").kind, "待办清单");
        assert_eq!(generate("写一个笔记应用").kind, "笔记");
        assert_eq!(generate("calculator 计算器").kind, "计算器");
        assert_eq!(generate("随便一个页面").kind, "通用页面");
        assert_eq!(generate("库存 进销存").kind, "库存管理");
        assert_eq!(generate("报价 invoice").kind, "报价单");
        assert_eq!(generate("问卷 survey").kind, "问卷报名");
    }

    #[test]
    fn templates_are_offline_single_file_html() {
        for prompt in ["总账", "待办", "笔记", "计算器", "随便"] {
            let app = generate(prompt);
            let html = app.html;
            assert!(html.trim_start().to_lowercase().starts_with("<!doctype html>"));
            assert!(html.contains("<script"));
            assert!(!html.contains("http://") && !html.contains("https://"));
            assert!(html.contains("localStorage"));
        }
    }

    #[test]
    fn uses_custom_template_before_builtin() {
        let root = std::env::temp_dir().join(format!("mynova-tpl-{}", std::process::id()));
        let dir = root.join(".mynova").join("templates");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("invoice.html"),
            "<!DOCTYPE html><html><body>INVOICE</body></html>",
        )
        .unwrap();
        let app = generate_with_root("帮我做 invoice 发票", &root);
        assert!(app.kind.contains("自定义模板"));
        assert!(app.html.contains("INVOICE"));
        let builtin = generate_with_root("总账管理", &root);
        assert_eq!(builtin.kind, "总账管理");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn validates_html_structure_and_external_links() {
        let good = r#"<!DOCTYPE html><html><head><meta name="viewport" content="width=device-width"><title>x</title></head><body><script>localStorage.setItem('a','1')</script></body></html>"#;
        let report = validate_html(good);
        assert!(report.ok(), "errors: {:?}", report.errors);
        let bad = "<div>no html</div><script>localStorage";
        let report = validate_html(bad);
        assert!(!report.ok());
        let external = r#"<!DOCTYPE html><html><head><title>x</title><script src="https://x/y.js"></script></head><body>localStorage</body></html>"#;
        let report = validate_html(external);
        assert!(report.warnings.iter().any(|w| w.contains("外链")));
    }

    #[test]
    fn splits_single_file_html() {
        let html = "<!DOCTYPE html><html><head><title>x</title><style>body{color:red}</style></head><body><h1>hi</h1><script>console.log(1)</script></body></html>";
        let split = split_html(html);
        assert!(split.index.contains("href=\"style.css\""));
        assert!(split.index.contains("src=\"app.js\""));
        assert!(!split.index.contains("body{color:red}"));
        assert_eq!(split.css, "body{color:red}");
        assert_eq!(split.js, "console.log(1)");
    }

    #[test]
    fn generic_escapes_prompt() {
        let app = generate("<script>alert(1)</script>");
        assert!(!app.html.contains("<script>alert(1)</script>"));
        assert!(app.html.contains("&lt;script&gt;"));
    }
}
