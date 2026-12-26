"""Tell later steps of a job the public address of the website it publishes.

`grapharch build` reads GRAPHARCH_SITE_URL when neither its command line nor
its sources state an address, also when it is offline."""

import os
import subprocess
import sys


def find(binary, repository):
    """The address, or None after printing why it is not known."""
    result = subprocess.run(
        [binary, "site-url", "--repository", repository],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=False,
    )
    address = result.stdout.strip()
    if result.returncode != 0:
        reason = " ".join(result.stderr.split())
        print(f"The public address of the website is not known: {reason}")
        return None
    if not address or len(address.split()) != 1:
        raise ValueError("grapharch site-url did not print one address")
    return address


def main():
    if os.environ.get("GRAPHARCH_SITE_URL"):
        return 0  # The workflow states the address itself.
    repository = "/".join(
        [os.environ["GITHUB_SERVER_URL"], os.environ["GITHUB_REPOSITORY"]]
    )
    address = find(os.environ["GRAPHARCH_BINARY"], repository)
    if address is not None:
        print(f"The website is published at {address}")
        with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as environment:
            environment.write(f"GRAPHARCH_SITE_URL={address}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
