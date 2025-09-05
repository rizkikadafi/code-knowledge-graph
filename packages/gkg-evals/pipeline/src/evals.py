import subprocess

def test_opencode():
    opencode_output = subprocess.run(["npx", "opencode-ai", "--help"], capture_output=True)
    print(opencode_output.stderr.decode("utf-8"))
    print(opencode_output.stdout.decode("utf-8"))

if __name__ == "__main__":
    print("Evals")
    test_opencode()