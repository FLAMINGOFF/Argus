"""Desktop sign-in through the native test host, ephemeral issuer and PostgreSQL."""
from team_contract import (Provider, Client, ROOT, BINARY, isolated_database,
    config, serve, init, stream, command, request_id)
import sys
import os
import json
import subprocess


def sign_in(env, server, team):
    with subprocess.Popen([ROOT/"target"/"debug"/"examples"/"ipc"],env=env, text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
        def call(kind, error=None, **options):
            payload = {"op":"team","workspace":"","operation":dict(kind=kind, **options),"request_id":request_id()}
            process.stdin.write(json.dumps(payload)+"\n")
            process.stdin.flush()
            data = json.loads(process.stdout.readline())
            assert not any(k in str(data) for k in ['"token":',"'token':","'verifier':","'authorization_url':"])
            if error:
                assert data["Err"]["code"] == error, data.get("Err")
                return
            assert "Ok" in data, data.get("Err")
            return data["Ok"]
        try:
            first = call("begin",server=server)
            call("cancel", ticket=first["ticket"])
            call("login","login_expired",ticket=first["ticket"])
            ticket = call("begin",server=server)
            assert call("login", ticket=ticket["ticket"])["subject"]=="analyst"
            assert call("workspaces")["items"][0]["id"]==team
            call("api","access_denied",team=team,action="members")
            call("prepare","private_evidence",team=team,options=dict(format="stream",input="password: Dummy"))
            options=dict(format="stream",input=json.dumps(stream("ORCHID-91","Orchid")),allow_exchange=True)
            info=call("prepare",team=team,options=options)
            assert call("api",team=team,action="events")["coverage"]==0
            call("upload","preview_changed",team=team,preview=info["preview"],digest="wrong")
            preview=call("upload",team=team,preview=info["preview"],digest=info["digest"])
            assert call("api",team=team,action="events")["coverage"]==0
            call("api",team=team,action="commit",payload={"preview_id":preview["id"],"hash":preview["hash"]})
            page=call("api",team=team,action="events",payload={"q":"Orchid"})
            assert page["coverage"] == 1 and page["items"][0]["id"]=="ORCHID-91"
            made=call("api",team=team,action="make_report",payload=dict(period="all",kind="summary",
                                                        locale="zh-CN",snapshot_id=page["snapshot_id"]))
            assert call("api",team=team,action="export",id=made["id"])["saved"]
            assert call("logout")["logged_out"]
            call("workspaces","login_required")
            print("PASS PKCE loopback / cancellation / no session secrets in IPC / local preview / server commit / aggregate export / logout")
        finally:
            process.stdin.close()


def main():
    assert __debug__
    with Provider() as issuer,isolated_database() as db:
        env=config(db,issuer)
        command(BINARY,"migrate",env=env)
        team=init(env,"owner")
        with serve(env) as base:
            admin=Client(base,team).login(issuer,"owner")
            admin.member("analyst","analyst",export=True)
            admin.member("reader")
            admin.member("reviewer","reviewer",export=True)
            client_env=dict(os.environ,ARGUS_TEST_ISSUER=issuer.base,ARGUS_TEST_TEAM=base.removesuffix("/v1"))
            issuer.desktop_signins=["analyst"]
            sign_in(client_env,client_env["ARGUS_TEST_TEAM"],team)
            if "--ui" in sys.argv:
                issuer.desktop_signins=["reviewer","owner","reader"]
                subprocess.run(["node","tests/team.mjs"],env=client_env,cwd=ROOT/"apps"/"desktop",check=True)
            assert not issuer.desktop_signins


if __name__=="__main__":
    main()
