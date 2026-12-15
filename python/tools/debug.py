import setup

ENABLED = setup.read_debug()


def log(message):
    if ENABLED:
        print(message, flush=True)
