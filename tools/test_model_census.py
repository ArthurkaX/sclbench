import sys, unittest
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import model_census as mc


class Census(unittest.TestCase):
    def test_normalize_hides_numbers(self):
        self.assertEqual(mc.normalize("LoadConst(Int(5))"), mc.normalize("LoadConst(Int(7))"))

    def test_normalize_keeps_variants(self):
        self.assertNotEqual(mc.normalize("Load(Var(1))"), mc.normalize("Swap"))


if __name__ == "__main__":
    unittest.main()
