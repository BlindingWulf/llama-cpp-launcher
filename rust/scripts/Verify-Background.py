"""Hidden process verification. No GUI automation or operating-system input APIs."""
import argparse, json, subprocess, time, socket
from pathlib import Path

parser=argparse.ArgumentParser()
parser.add_argument('--exe',required=True,type=Path)
parser.add_argument('--model',required=True,type=Path)
parser.add_argument('--app-root',required=True,type=Path)
parser.add_argument('--output',required=True,type=Path)
args=parser.parse_args()
args.output.mkdir(parents=True,exist_ok=True)
checks={}

def run(name,options,timeout=100):
    report=args.output/(name+'.json')
    command=[str(args.exe),*options,'--data-dir',str(args.output/(name+'-data')),'--report',str(report),'--app-root',str(args.app_root)]
    result=subprocess.run(command,creationflags=subprocess.CREATE_NO_WINDOW,timeout=timeout)
    body=json.loads(report.read_text())
    if result.returncode or not body.get('passed'): raise RuntimeError(name+': '+body.get('error','verification failed'))
    checks[name]=body
    return body

def reachable(port):
    with socket.socket() as sock:
        sock.settimeout(.3)
        return sock.connect_ex(('127.0.0.1',port))==0

def wait_closed(port):
    deadline=time.monotonic()+8
    while reachable(port) and time.monotonic()<deadline: time.sleep(.1)
    if reachable(port): raise RuntimeError('Verification server leaked a listening port')

for mode in ['Off','ngram-simple','ngram-map-k','ngram-map-k4v','ngram-mod','ngram-cache']:
    run('inference-'+mode,['--verify-inference',str(args.model),'--ngram',mode])

detached=run('detached',['--verification-host',str(args.model),'--mode','detach'])
if not reachable(detached['port']): raise RuntimeError('Healthy server did not survive launcher host exit')
result=subprocess.run([str(args.exe),'--reconnect-stop','--data-dir',str(args.output/'detached-data'),'--report',str(args.output/'reconnected.json')],creationflags=subprocess.CREATE_NO_WINDOW,timeout=20)
reconnected=json.loads((args.output/'reconnected.json').read_text())
if result.returncode or reconnected.get('reconnected_pid')!=detached['pid']: raise RuntimeError('Reconnection did not preserve process identity')
checks['detach-reconnect-stop']={'passed':True,'same_process':True}
wait_closed(detached['port'])

dropped=run('drop-job',['--verification-host',str(args.model),'--mode','drop-job'])
wait_closed(dropped['port'])
checks['job-drop-kills-server']={'passed':True}

report=args.output/'abrupt.json'
host=subprocess.Popen([str(args.exe),'--verification-host',str(args.model),'--mode','hold','--data-dir',str(args.output/'abrupt-data'),'--report',str(report),'--app-root',str(args.app_root)],creationflags=subprocess.CREATE_NO_WINDOW)
try:
    deadline=time.monotonic()+100
    while not report.exists() and host.poll() is None and time.monotonic()<deadline: time.sleep(.1)
    if not report.exists(): raise RuntimeError('Abrupt-exit host never became ready')
    body=json.loads(report.read_text())
    if not body.get('passed'): raise RuntimeError('Abrupt-exit startup failed')
    host.kill(); host.wait(timeout=5); wait_closed(body['port'])
    checks['abrupt-host-exit-kills-server']={'passed':True}
finally:
    if host.poll() is None: host.kill(); host.wait(timeout=5)

(args.output/'background-results.json').write_text(json.dumps({'passed':True,'desktop_input_used':False,'checks':checks},indent=2))
print(json.dumps({'passed':True,'checks':len(checks),'desktop_input_used':False}))
