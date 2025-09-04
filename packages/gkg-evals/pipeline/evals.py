import subprocess

def test_opencode():
    opencode_output = subprocess.run(["npx", "opencode-ai", "--help"], capture_output=True)
    print(opencode_output.stdout)

if __name__ == "__main__":
    print("Evals")
    #test_opencode()
