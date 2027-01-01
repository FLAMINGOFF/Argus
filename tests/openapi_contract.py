"""Validate the actual integration traffic against the versioned API."""
from pathlib import Path
import re
from urllib.parse import urlsplit

from jsonschema import Draft202012Validator, FormatChecker
import yaml

SPEC = yaml.safe_load((Path(__file__).resolve().parents[1] / "contracts/team-v1.openapi.yaml").read_text())
ROUTES = {(method.upper(), route): details for route, verbs in SPEC["paths"].items()
          for method, details in verbs.items()}
COVERED = set()
CHECKER = FormatChecker()


def validate(schema, value):
    # Resolve only fragment references within the checked-in document.
    wrapper = {"components": SPEC["components"], "allOf": [schema]}
    problem = next(Draft202012Validator(wrapper, format_checker=CHECKER).iter_errors(value), None)
    if problem:
        # Do not echo the response or credentials, even in a CI failure.
        raise AssertionError(("schema violation", problem.json_path, problem.validator))


def check(method, path, body, status, response):
    for (verb, route), operation in ROUTES.items():
        if verb == method and re.fullmatch(route.replace("{id}", "[^/]+"), urlsplit(path).path):
            if status >= 400:
                validate(SPEC["components"]["schemas"]["Error"], response)
            else:
                if verb == "POST":
                    validate(operation["requestBody"]["content"]["application/json"]["schema"], body)
                validate(operation["responses"]["200"]["content"]["application/json"]["schema"], response)
                COVERED.add(operation["operationId"])
            return
    # Mutation tests intentionally call a method that has no route.
    assert status == 405 and method == "DELETE" and path == "/audit"
    validate(SPEC["components"]["schemas"]["Error"], response)


def assert_coverage():
    expected = {op["operationId"] for op in ROUTES.values()}
    assert len(ROUTES) == len(expected) and expected == COVERED, sorted(expected - COVERED)
    print(f"PASS {len(expected)} documented HTTP operations validated against OpenAPI 3.1")
