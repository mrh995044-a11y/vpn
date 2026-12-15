import {useEffect, useRef, useState, type ReactNode} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {AnimatePresence, motion, MotionConfig} from 'framer-motion';

type Quota = {used_gb:number;limit_gb:number;remaining_gb:number;reset_day:number;status:'ACTIVE'|'LOCKED'};
type Api = {endpoint:string;token:string;certificate:string};
type Mode = 'tun'|'proxy';
type Page = 'dashboard'|'profile';

function Icon({name,size=18}:{name:string;size?:number}) {
  const icons:Record<string,ReactNode> = {
    shield:<><path d="M12 22s8-4 8-11V5l-8-3-8 3v6c0 7 8 11 8 11Z"/><path d="m9 12 2 2 4-4"/></>,
    grid:<><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></>,
    sliders:<><path d="M4 7h16M4 17h16"/><circle cx="9" cy="7" r="2" fill="currentColor"/><circle cx="15" cy="17" r="2" fill="currentColor"/></>,
    power:<><path d="M12 2v10"/><path d="M6.2 5.6a9 9 0 1 0 11.6 0"/></>,
    arrow:<path d="m9 18 6-6-6-6"/>,
    arrowUp:<path d="M7 17 17 7M7 7h10v10"/>,
    globe:<><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></>,
    lock:<><rect x="4" y="10" width="16" height="11" rx="2"/><path d="M8 10V7a4 4 0 1 1 8 0v3"/></>,
    activity:<path d="M2 12h4l3-8 5 16 3-8h5"/>,
    info:<><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></>,
    bolt:<path d="m13 2-9 12h7l-1 8 10-12h-7z"/>,
    check:<path d="m5 12 4 4L19 6"/>,
    copy:<><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></>,
  };
  return <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{icons[name]}</svg>;
}

const cardAnimation = {hidden:{opacity:0,y:18}, show:{opacity:1,y:0}};
const gridAnimation = {hidden:{},show:{transition:{staggerChildren:.075,delayChildren:.08}}};

function Reactor({running,busy,onToggle}:{running:boolean;busy:boolean;onToggle:()=>void}) {
  return <div className={`reactor-scene ${running?'is-active':''} ${busy?'is-busy':''}`}>
    <div className="reactor-halo" aria-hidden="true"/>
    <div className="reactor-orbit orbit-outer" aria-hidden="true"><i/><i/><i/></div>
    <div className="reactor-orbit orbit-middle" aria-hidden="true"><i/><i/></div>
    <div className="reactor-orbit orbit-inner" aria-hidden="true"/>
    <div className="reactor-ticks" aria-hidden="true"/>
    <div className="reactor-sparks" aria-hidden="true"><i/><i/><i/><i/><i/><i/></div>
    {running&&<div className="reactor-pulse" aria-hidden="true"><i/><i/></div>}
    <motion.button className="power-core" whileHover={{scale:1.045}} whileTap={{scale:.94}} onClick={onToggle} disabled={busy} aria-label={running?'Stop connection':'Start connection'}>
      <span className="power-core-inner"><Icon name="power" size={34}/><span>{busy?'PLEASE WAIT':running?'DISCONNECT':'CONNECT'}</span></span>
    </motion.button>
    <div className="reactor-caption left" aria-hidden="true"><span>SYS</span><b>01 / 03</b></div>
    <div className="reactor-caption right" aria-hidden="true"><span>ENGINE</span><b>XRAY</b></div>
  </div>;
}

function Gauge({quota}:{quota:Quota|null}) {
  const pct=quota && quota.limit_gb>0 ? Math.max(0,Math.min(100,quota.used_gb/quota.limit_gb*100)) : 0;
  return <div className="gauge-wrap">
    <svg className="gauge" viewBox="0 0 240 150" aria-hidden="true">
      <defs><linearGradient id="arcGradient"><stop stopColor="#326dff"/><stop offset="1" stopColor="#63f8ec"/></linearGradient></defs>
      <path d="M 25 126 A 95 95 0 0 1 215 126" fill="none" stroke="#1b2b3a" strokeWidth="10" strokeLinecap="round"/>
      <motion.path d="M 25 126 A 95 95 0 0 1 215 126" fill="none" stroke={pct>=85?'#f8b55d':'url(#arcGradient)'} strokeWidth="10" strokeLinecap="round" pathLength="100" initial={{strokeDasharray:'0 100'}} animate={{strokeDasharray:`${pct} 100`}} transition={{duration:1.1,ease:'easeOut'}}/>
      <path d="M 14 126 A 106 106 0 0 1 226 126" fill="none" stroke="#36505c" strokeWidth="1" strokeDasharray="2 6"/>
    </svg>
    <div className="gauge-center"><strong>{quota?`${pct.toFixed(1)}%`:'—'}</strong><span>OF MONTHLY LIMIT</span></div>
    <div className="gauge-extents"><span>0 GB</span><span>{quota?`${quota.limit_gb} GB`:'LIMIT'}</span></div>
  </div>;
}

type ProbeState = 'idle'|'checking'|'success'|'failed';
function SignalPanel({mode,probeState,latency,samples,onProbe}:{mode:Mode;probeState:ProbeState;latency:number|null;samples:number[];onProbe:()=>void}) {
  const min = Math.min(...samples);
  const max = Math.max(...samples);
  const points = samples.map((value,index)=>`${samples.length===1?140:(index/(samples.length-1))*280},${44-((value-min)/(max-min||1))*34}`).join(' ');
  return <motion.section className="panel signal-panel" variants={cardAnimation} transition={{duration:.5}}>
    <div className="card-heading"><div><div className="kicker"><span className="kicker-dot"/> SERVER REACHABILITY</div><h2>Test your connection.</h2><p className="card-description">TCP handshake on your current network route. Test again after connecting.</p></div><span className="small-badge">{mode==='tun'?'TUN MODE':'PROXY MODE'}</span></div>
    <div className="probe-content"><div className={`probe-result ${probeState}`} aria-live="polite"><span className="probe-ring"><Icon name="activity" size={19}/></span><div><AnimatePresence mode="wait"><motion.strong key={probeState==='success'?`success-${latency}`:probeState} initial={{opacity:0,y:5}} animate={{opacity:1,y:0}} exit={{opacity:0,y:-5}} transition={{duration:.18}}>{probeState==='checking'?'Testing…':probeState==='success'&&latency!==null?`${latency} ms`:probeState==='failed'?'No response':'Not tested'}</motion.strong></AnimatePresence><small>{probeState==='success'?'TCP HANDSHAKE':probeState==='failed'?'CHECK ADDRESS AND FIREWALL':'SERVER REACHABILITY'}</small></div></div><motion.button whileTap={{scale:.95}} className="probe-button" onClick={onProbe} disabled={probeState==='checking'}>{probeState==='checking'?'TESTING…':'TEST SERVER'} <Icon name="arrowUp" size={14}/></motion.button></div>
    {samples.length>0&&<motion.div className="probe-history" initial={{opacity:0,height:0}} animate={{opacity:1,height:'auto'}} transition={{duration:.3}}>
      <div className="probe-history-heading"><span>RECENT TCP TESTS · {samples.length}/8</span><span>BEST {min} MS</span></div>
      <svg viewBox="0 0 280 50" preserveAspectRatio="none" role="img" aria-label={`TCP handshake samples in milliseconds: ${samples.join(', ')}`}><path d="M0 44H280 M0 24H280 M0 4H280" stroke="#35515c" strokeWidth=".5" strokeDasharray="3 6"/>{samples.length>1&&<motion.path key={samples.join('-')} d={`M ${points.split(' ').join(' L ')}`} fill="none" stroke="#92f5e7" strokeWidth="2" vectorEffect="non-scaling-stroke" pathLength="100" initial={{strokeDasharray:"0 100",opacity:.4}} animate={{strokeDasharray:"100 0",opacity:1}} transition={{duration:.65,ease:'easeOut'}}/>}{samples.map((v,i)=><circle key={i} cx={samples.length===1?140:(i/(samples.length-1))*280} cy={44-((v-min)/(max-min||1))*34} r="2.4" fill="#b9fff5"/>)}</svg>
    </motion.div>}
    <div className="probe-disclaimer"><Icon name="info" size={13}/> This is not a speed test or proof the VPN is authenticated.</div>
  </motion.section>;
}

function App() {
  const [mode,setMode]=useState<Mode>('tun');
  const [uri,setUri]=useState(''); const [endpoint,setEndpoint]=useState(''); const [token,setToken]=useState(''); const [cert,setCert]=useState('');
  const [running,setRunning]=useState(false); const [busy,setBusy]=useState(false); const [data,setData]=useState<Quota|null>(null); const [error,setError]=useState('');
  const [page,setPage]=useState<Page>('dashboard'); const [api,setApi]=useState<Api|null>(null);
  const [probeState,setProbeState]=useState<ProbeState>('idle'); const [latency,setLatency]=useState<number|null>(null); const [samples,setSamples]=useState<number[]>([]); const probeVersion=useRef(0);
  const desktop=typeof window!=='undefined' && '__TAURI_INTERNALS__' in window;

  async function refresh(input:Api) { try {const q=await invoke<Quota>('quota',{input});setData(q);setError('');} catch(e){setData(null);setError(String(e));} }
  useEffect(()=>{if(!desktop)return;invoke<boolean>('is_running').then(setRunning).catch(()=>{});const timer=setInterval(()=>invoke<boolean>('is_running').then(setRunning).catch(()=>setRunning(false)),3000);return()=>clearInterval(timer)},[desktop]);
  useEffect(()=>{if(!desktop||!api)return;refresh(api);const timer=setInterval(()=>refresh(api),30000);return()=>clearInterval(timer)},[api,desktop]);
  useEffect(()=>{probeVersion.current++;setProbeState('idle');setLatency(null);setSamples([])},[uri,mode,running]);
  async function probe(){
    if(!desktop){setError('Open the installed desktop app to test your server.');return;}
    if(!uri.trim()){setError('Add a VLESS profile before testing your server.');setPage('profile');return;}
    const version=++probeVersion.current;setProbeState('checking');setLatency(null);
    try {const result=await invoke<number>('probe_server',{uri});if(version===probeVersion.current){setLatency(result);setSamples(previous=>[...previous,result].slice(-8));setProbeState('success')}}
    catch {if(version===probeVersion.current)setProbeState('failed')}
  }
  async function toggle(){
    if(!desktop){setError('Open the installed desktop app to start a connection.');return;}
    if(!running&&!uri.trim()){setError('Add a VLESS profile before connecting.');setPage('profile');return;}
    setBusy(true);setError('');
    try {if(running){await invoke('disconnect');setRunning(false)}else{await invoke('connect',{uri,mode});setRunning(true)}}catch(e){setError(String(e))}finally{setBusy(false)}
  }
  function saveProfile(){setPage('dashboard');setData(null);setError('');setApi(endpoint.trim()&&token.trim()&&cert.trim()?{endpoint,token,certificate:cert}:null)}
  const status=busy?'STARTING':running?'PROCESS RUNNING':'DISCONNECTED';
  const quotaMessage=data?.status==='LOCKED'?'Quota guard locked':data&&data.limit_gb>0&&data.used_gb/data.limit_gb>=.85?'Approaching limit':data?'Telemetry available':'No telemetry connected';

  return <MotionConfig reducedMotion="user"><div className="app-shell">
    <aside className="sidebar">
      <div className="brand"><div className="brand-mark"><Icon name="shield" size={22}/></div><div><strong>cyber<span>tunnel</span><i>.</i></strong><small>YOUR PRIVATE SPACE</small></div></div>
      <div className="sidebar-group-label">WORKSPACE <span>01</span></div>
      <nav aria-label="Main navigation">
        <button className={`nav-item ${page==='dashboard'?'selected':''}`} onClick={()=>setPage('dashboard')}><Icon name="grid"/><span>Overview</span><Icon name="arrow" size={14}/></button>
        <button className={`nav-item ${page==='profile'?'selected':''}`} onClick={()=>setPage('profile')}><Icon name="sliders"/><span>Connection profile</span><Icon name="arrow" size={14}/></button>
      </nav>
      <div className="side-card"><div className="side-card-top"><span className="side-icon"><Icon name="shield" size={17}/></span><span>YOUR SPACE <i>✳</i></span></div><strong>Make it yours.</strong><p>One profile. A little more control over your connection.</p><button onClick={()=>setPage('profile')}>SET UP PROFILE <Icon name="arrowUp" size={13}/></button><div className="side-card-orb"/></div>
      <div className="sidebar-footer"><span><i/> SYSTEM READY</span><span>V 0.1</span></div>
    </aside>
    <main className="main-area">
      <header className="topbar"><div className="breadcrumb"><span>WORKSPACE</span><b>/</b>{page==='dashboard'?'OVERVIEW':'CONNECTION PROFILE'}</div><div className="topbar-right"><span className={`top-status ${running?'online':''}`}><i/>{running?'PROCESS RUNNING':'NOT CONNECTED'}</span><span className="top-divider"/><span className="avatar">CT</span></div></header>
      <div className="mobile-nav"><button className={page==='dashboard'?'active':''} onClick={()=>setPage('dashboard')}>Overview</button><button className={page==='profile'?'active':''} onClick={()=>setPage('profile')}>Profile</button></div>
      <div className="content">
        <AnimatePresence mode="wait">
        {page==='dashboard'?<motion.div key="dashboard" initial={{opacity:0,y:9}} animate={{opacity:1,y:0}} exit={{opacity:0,y:-6}} transition={{duration:.24}}>
          <div className="page-heading"><div><div className="eyebrow"><span/> A LITTLE MORE PRIVATE <span className="heading-index">/ 001</span></div><h1>Your connection<span>.</span></h1><p>A calmer corner of the internet, just for you.</p></div><button className="outline-button" onClick={()=>setPage('profile')}><Icon name="sliders" size={16}/> Edit profile <Icon name="arrowUp" size={14}/></button></div>
          <AnimatePresence>{error&&<motion.div className="alert" role="alert" initial={{opacity:0,y:-6}} animate={{opacity:1,y:0}} exit={{opacity:0}}><Icon name="info"/>{error}</motion.div>}</AnimatePresence>
          <motion.div className="dashboard-grid" variants={gridAnimation} initial="hidden" animate="show">
            <motion.section className="panel connection-panel" variants={cardAnimation} transition={{duration:.5}}>
              <div className="card-heading"><div><div className="kicker"><span className="kicker-dot"/> CONNECTION STATUS</div><h2>Your tunnel</h2></div><span className={`status-pill ${running?'online':busy?'pending':'offline'}`}><i/>{status}</span></div>
              <Reactor running={running} busy={busy} onToggle={toggle}/>
              <div className="reactor-copy"><h3>{busy?'Getting things ready':running?(mode==='tun'?'Tunnel process is running':'Proxy process is running'):'Ready when you are'}<span>.</span></h3><p>{running?(mode==='tun'?'Verify your public IP and DNS before relying on the tunnel.':'Configure your applications to use the local HTTP proxy.'):(mode==='tun'?'Start the experimental device tunnel when you’re ready.':'Start the proxy to route supported applications.')}</p></div>
              <div className="connection-meta"><div><span className="meta-icon"><Icon name="globe" size={16}/></span><span><small>CONNECTION MODE</small><b>{mode==='tun'?'Device tunnel':'HTTP proxy'}</b></span></div><div><span className="meta-icon"><Icon name="lock" size={16}/></span><span><small>PROTOCOL</small><b>VLESS / REALITY</b></span></div><button onClick={()=>setPage('profile')} aria-label="Edit connection profile"><Icon name="arrow"/></button></div>
            </motion.section>
            <motion.section className="panel quota-panel" variants={cardAnimation} transition={{duration:.5}}>
              <div className="card-heading"><div><div className="kicker"><span className="kicker-dot"/> YOUR ALLOWANCE</div><h2>Monthly usage</h2></div><span className="square-icon"><Icon name="activity" size={17}/></span></div>
              <Gauge quota={data}/>
              <div className="quota-stat-row"><div><span className="stat-label"><i className="cyan-dot"/> USED</span><strong>{data?data.used_gb.toFixed(3):'—'} <em>GB</em></strong></div><div><span className="stat-label"><i className="slate-dot"/> REMAINING</span><strong>{data?data.remaining_gb.toFixed(3):'—'} <em>GB</em></strong></div></div>
              <div className="quota-footer"><span className={data?.status==='LOCKED'?'warning-text':''}><i/> {quotaMessage}</span><span>{data?`RESETS ON DAY ${data.reset_day}`:'OPTIONAL API'}</span></div>
            </motion.section>
            <SignalPanel mode={mode} probeState={probeState} latency={latency} samples={samples} onProbe={probe}/>
            <motion.section className="panel details-panel" variants={cardAnimation} transition={{duration:.5}}><div className="card-heading"><div><div className="kicker"><span className="kicker-dot"/> THE DETAILS</div><h2>At a glance</h2></div><span className="details-count">03</span></div>
              <div className="detail-list"><div><span><Icon name="globe" size={16}/> Route</span><b>{mode==='tun'?'Device tunnel · experimental':'Application proxy'}</b></div><div><span><Icon name="lock" size={16}/> Protocol</span><b>REALITY / TLS</b></div><div><span><Icon name="activity" size={16}/> Telemetry</span><b>{data?'Available':'Not configured'}</b></div></div>
              <button className="text-link" onClick={()=>setPage('profile')}>MANAGE YOUR PROFILE <span>↗</span></button>
            </motion.section>
          </motion.div>
          <motion.div className="notice" initial={{opacity:0}} animate={{opacity:1}} transition={{delay:.35}}><span className="notice-icon"><Icon name="info" size={17}/></span><p><strong>About {mode==='tun'?'TUN':'proxy'} mode.</strong> {mode==='tun'?'There is no persistent kill switch: traffic may bypass the tunnel if Xray stops. Verify IP, DNS and IPv6 before use.':'Only apps configured to use the HTTP proxy are routed through Xray. There is no kill switch or automatic system proxy configuration.'}</p><span className="notice-tag">GOOD TO KNOW</span></motion.div>
        </motion.div>:<motion.div key="profile" initial={{opacity:0,y:9}} animate={{opacity:1,y:0}} exit={{opacity:0,y:-6}} transition={{duration:.24}}>
          <div className="page-heading"><div><div className="eyebrow"><span/> MAKE IT YOURS <span className="heading-index">/ 002</span></div><h1>Your profile<span>.</span></h1><p>Everything you need to get connected.</p></div><button className="outline-button" onClick={()=>setPage('dashboard')}>Back to overview <Icon name="arrow" size={14}/></button></div>
          {error&&<div className="alert" role="alert"><Icon name="info"/>{error}</div>}
          <div className="profile-layout"><section className="panel profile-panel"><div className="card-heading profile-heading"><div><div className="kicker"><span className="kicker-dot"/> YOUR CONNECTION</div><h2>Set up your space.</h2><p className="card-description">Paste the details from your server. Your profile stays in this session.</p></div><span className="square-icon"><Icon name="lock"/></span></div>
            <div className="form-section"><div className="form-section-title"><span>01</span><div><strong>Connection mode</strong><p>Choose how your traffic should be routed.</p></div></div>
              <div className="mode-options" role="group" aria-label="Connection mode"><button type="button" disabled={running} className={`mode-option ${mode==='tun'?'selected':''}`} onClick={()=>setMode('tun')}><span className="mode-icon"><Icon name="globe"/></span><span><b>Device tunnel</b><small>Experimental · requires admin</small></span><i>{mode==='tun'&&<Icon name="check" size={13}/>}</i></button><button type="button" disabled={running} className={`mode-option ${mode==='proxy'?'selected':''}`} onClick={()=>setMode('proxy')}><span className="mode-icon"><Icon name="activity"/></span><span><b>HTTP proxy</b><small>For configured applications</small></span><i>{mode==='proxy'&&<Icon name="check" size={13}/>}</i></button></div>
              <div className="mode-note"><Icon name="info" size={15}/><span>{mode==='tun'?'TUN changes Windows routes and DNS. Filters are removed when Xray exits; this is not a persistent kill switch.':'Only apps configured to use 127.0.0.1:17890 are routed through the proxy.'}{running?' Disconnect to change modes.':''}</span></div>
            </div>
            <div className="form-section"><div className="form-section-title"><span>02</span><div><strong>Import your profile</strong><p>Add the VLESS connection URI from your server.</p></div></div><label className="field">VLESS CONNECTION URI<textarea value={uri} onChange={e=>setUri(e.target.value)} placeholder="vless://..." rows={3} spellCheck={false}/></label></div>
            <div className="form-section telemetry-section"><div className="form-section-title"><span>03</span><div><strong>Bandwidth telemetry <em>OPTIONAL</em></strong><p>Only needed if your server provides the CyberTunnel API.</p></div></div><div className="form-grid"><label className="field">API URL<input value={endpoint} onChange={e=>setEndpoint(e.target.value)} placeholder="https://your-server:8443/quota" spellCheck={false}/></label><label className="field">API TOKEN<input type="password" value={token} onChange={e=>setToken(e.target.value)} placeholder="Your secret token" autoComplete="off"/></label></div><label className="field">API CERTIFICATE (PEM)<textarea value={cert} onChange={e=>setCert(e.target.value)} placeholder={'-----BEGIN CERTIFICATE-----\n...\n-----END CERTIFICATE-----'} rows={5} spellCheck={false}/></label></div>
            <div className="form-bottom"><p><Icon name="shield" size={16}/> Certificate verification stays enabled.</p><motion.button whileTap={{scale:.96}} className="primary-button" onClick={saveProfile}>Save profile <span>↗</span></motion.button></div>
          </section><aside className="profile-aside"><div className="aside-orb"><span><Icon name="lock" size={23}/></span></div><span className="aside-tag">A NOTE ON PRIVACY</span><h3>Your keys.<br/>Your space<span>.</span></h3><p>Your profile is temporarily written to your user application-data directory while Xray is running. Keep your profile and token private.</p><div className="aside-line"/><div className="aside-item"><Icon name="check" size={14}/> Certificate verification enabled</div><div className="aside-item"><Icon name="check" size={14}/> No profile saved by the interface</div></aside></div>
        </motion.div>}
        </AnimatePresence>
        <footer><span>CYBERTUNNEL <i>/</i> YOUR NETWORK, YOUR RULES.</span><span>DESIGNED FOR A QUIETER INTERNET <b>✳</b></span></footer>
      </div>
    </main>
  </div></MotionConfig>;
}
export default App;
