const fs=require('fs'),f='src/App.svelte';let s=fs.readFileSync(f,'utf8').replaceAll('\r','')
function sub(a,b){if(!s.includes(a))throw Error(a);s=s.replace(a,b)}
sub('import Instances','import Resources from "./Resources.svelte";import Instances')
let a=s.indexOf('  function navigate('),b=s.indexOf('  async function toggleDone',a)
s=s.slice(0,a)+`
 type View={task:Chat,text:string,photo:string,model:string}
 let views:View[]=[],running="",strip:HTMLElement
 function stash(){
 const v={task:current,text:draft,photo:image,model:selected}
 views=views.some(t=>t.task.id===current.id)?views.map(t=>t.task.id===current.id?v:t):[...views,v]
 }
 function navigate(task?:Chat){
 if(reading||current.id===task?.id)return
 open(task||{...blank(),codex:current.codex})
 }
 function closeTab(id:string,deleted=false){
 if(reading||id===running)return
 stash()
 const row=views.find(v=>v.task.id===id)
 if(!deleted&&(row?.text||row?.photo)&&!confirm("Discard this tab's unsent draft?"))return
 const local=views.filter(v=>(v.task.project||"")===project)
 const i=local.findIndex(v=>v.task.id===id)
 views=views.filter(v=>v.task.id!==id)
 if(current.id===id)open(local[i+1]?.task||local[i-1]?.task||blank(),false)
 }
`+s.slice(b)
sub('    current = blank(),','    current = blank(),')
sub('  const suggestionsXX'.replace('  const suggestionsXX','  const ident ='), '  stash();\n  const ident =')
sub('    image = "";\n    current = c;',`    if(remember)stash()
 const v=views.find(v=>v.task.id===c.id)
 current=v?.task||c
 if(v?.model)selected=v.model
 image=v?.photo||""`)
sub('function open(c = blank())','function open(c = blank(),remember=true)')
sub('draft = error = status = "";',`draft=v?.text||"";error="";if(!busy)status=""
 stash()
 tick().then(()=>strip?.querySelector(".activeTab")?.scrollIntoView({block:"nearest",inline:"nearest"}))`)
sub('      open();','      closeTab(current.id,true);')
sub('async function persist() {\n    const c = current;', 'async function persist(c=current) {')
sub('      sessionStorage.restore = JSON.stringify({','      stash();sessionStorage.restore = JSON.stringify({tabs:views.map(v=>({...v,task:{...v.task,items:[]}})),')
sub('        open(\n          chats.find', '        if(saved.tabs)views=saved.tabs.map((v:View)=>({...v,task:chats.find(c=>c.id===v.task.id)||v.task}));open(\n          chats.find')
sub('          chats.find((c) => c.id === saved.id) || {','          chats.find((c) => c.id === saved.id) || views.find(v=>v.task.id===saved.id)?.task || {')
sub('            fork: saved.fork,\n          },','            fork: saved.fork,\n          },false,')
sub('    busy = true;', '    const session=current;running=session.id;busy = true;')
a=s.indexOf('    await persist();',s.indexOf('const session=current'));b=s.indexOf('  function render(',a)
let part=s.slice(a,b).replaceAll('await persist();','await persist(session);').replaceAll('current.', 'session.').replaceAll('current = current;', 'if(current===session)current=session;views=[...views];').replaceAll('scroll();','if(current===session)scroll();').replace('busy = false;', 'busy = false;running="";').replace('box.focus();','if(current===session)box.focus();')
s=s.slice(0,a)+part+s.slice(b)
sub('  <main>',`  <main>
 <div class="tabs" bind:this={strip} aria-label="Open sessions">
 {#each views.filter(v=>(v.task.project||"")===project) as v (v.task.id)}
 <div class:activeTab={v.task.id===current.id}>
 <button class="tabName" title={v.task.title||"New task"} onclick={()=>navigate(v.task)}>{running===v.task.id?"● ":v.task.codex?"◇ ":""}{v.task.title||"New task"}{(current.id===v.task.id?draft||image:v.text||v.photo)?" *":""}</button>
 <button disabled={running===v.task.id||reading} title="Close tab" onclick={()=>closeTab(v.task.id)}><X/></button></div>
 {/each}
 <button title="New session" disabled={reading} onclick={()=>navigate()}><Plus/></button>
 </div>`)
sub('disabled={busy} onclick={() => navigate()}', 'disabled={reading} onclick={() => navigate()}')
sub('disabled={busy}\n            onclick={() => navigate(c)}','disabled={reading}\n            onclick={() => navigate(c)}')
sub('{#if busy && j === current.items.length - 1}', '{#if running===current.id && j === current.items.length - 1}')
sub('{#if busy}<button\n              class="primary"', '{#if busy&&running!==current.id}<button onclick={()=>navigate(views.find(v=>v.task.id===running)?.task)}>View run</button>{:else if busy}<button\n              class="primary"')
sub('      <small>Workspace</small>\n      <div>', '      <Resources/><small>Workspace</small>\n      <div>')
sub('        "Project tasks",','        "Session tabs","Local resources","Project tasks",')
s=s.replaceAll('photo = image;\n        open(', 'photo = image;draft=image="";\n        open(')
fs.writeFileSync(f,s)
