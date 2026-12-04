from pathlib import Path
import os

ROOT_DIR = Path(__file__).resolve().parent.parent
FRONTEND_DIR = ROOT_DIR / "frontend"


def get_data_dir() -> Path:
    custom = os.environ.get("COURSNOTE_DATA_DIR")
    if custom:
        return Path(custom).resolve()
    return ROOT_DIR / "data"
