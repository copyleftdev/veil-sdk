"""Test provisioning, receipt selection and cleanup with synthetic CLI responses."""
from argparse import Namespace
import json
import unittest
from unittest.mock import patch
import hosted_cloud


class Lifecycle(unittest.TestCase):
    def exercise(self, failure, *, provider="aws"):
        resources = {}
        cases = []
        project = "veil-qualification"
        who = (["manager","reader","denied"] if provider == "aws" else
               [f"{role}@{project}.iam.gserviceaccount.com" for role in ("manager","reader","denied")])
        args = Namespace(provider=provider,account="123456789012" if provider == "aws" else project,
                         region="test-region",manager=who[0],reader=who[1],denied=who[2],inspect_only=False)
        def cli(command,env,**kwargs):
            if command[:2] == ["aws","sts"]:
                return json.dumps({"Account":args.account,"UserId":env["AWS_PROFILE"]})
            if command[:3] == ["gcloud","auth","print-access-token"]:
                return "fixture"
            if command[0] == "cargo":
                cases.append((env["VEIL_QUALIFY_VERSION"], bool(env["VEIL_QUALIFY_EXPECT"])))
                if failure == "reader":
                    raise RuntimeError("fixture read failed")
                return "test qualified_version_reaches_the_approved_field_once ... ok"
            if "list-secrets" in command:
                return json.dumps({"SecretList":[{"Name":name} for name in resources]})
            if command[:3] == ["gcloud","secrets","list"]:
                return json.dumps([{"name":name} for name in resources])
            if "create-secret" in command or "create" in command:
                name = command[command.index("--name")+1] if provider=="aws" else command[3]
                resources[name] = 1
                if failure == "lost-create-response":
                    raise RuntimeError("fixture timeout")
                return '{"VersionId":"1"}'
            if "delete-secret" in command or "delete" in command:
                name = command[command.index("--secret-id")+1] if provider=="aws" else command[3]
                del resources[name]
                return "{}"
            if "put-secret-value" in command:
                return '{"VersionId":"2"}'
            if "add" in command:
                return '{"name":"versions/1"}'
            self.fail(command)
        with patch.object(hosted_cloud,"command",side_effect=cli):
            if failure:
                with self.assertRaises(RuntimeError):
                    hosted_cloud.qualify(args,{"cases":[]})
            else:
                hosted_cloud.qualify(args,{"cases":[]})
                self.assertEqual(len(cases),5)
                self.assertEqual([ok for _,ok in cases],[True,True,True,False,False])
        self.assertEqual(resources,{})

    def test_lifecycle(self):
        for provider in ("aws","gcp"):
            for failure in (None,"lost-create-response","reader"):
                with self.subTest(provider=provider,failure=failure):
                    self.exercise(failure,provider=provider)


if __name__ == "__main__":
    unittest.main()
