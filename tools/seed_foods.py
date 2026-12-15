"""Builds assets/foods.json: common generic foods with per-100 g values.

For each food, Open Food Facts is searched (English and Spanish names), hits whose name is
essentially the food are kept, and the median of their values is taken. The median is checked
against a reference (USDA-style values); when OFF has too few clean hits or disagrees, the
reference is used. Runs in batches with pauses.

    python -I tools/seed_foods.py
"""
import json, statistics, sys, time, unicodedata, urllib.parse, urllib.request
from pathlib import Path

UA = "Loser/0.1 (personal calorie tracker; seed builder)"
OUT = Path(__file__).resolve().parent.parent / "assets" / "foods.json"
BATCH, PAUSE = 15, 4.0

# id, English name, Spanish names, reference kcal/P/C/F per 100 g, servings [(label, g)], ml
F = [
    # Fruit
    ("banana", "Banana", ["banana"], (89, 1.1, 22.8, 0.3), [("1 medium", 120)]),
    ("apple", "Apple", ["manzana"], (52, 0.3, 13.8, 0.2), [("1 medium", 180)]),
    ("orange", "Orange", ["naranja"], (47, 0.9, 11.8, 0.1), [("1 medium", 130)]),
    ("mandarin", "Mandarin", ["mandarina"], (53, 0.8, 13.3, 0.3), [("1 medium", 80)]),
    ("pear", "Pear", ["pera"], (57, 0.4, 15.2, 0.1), [("1 medium", 180)]),
    ("peach", "Peach", ["durazno"], (39, 0.9, 9.5, 0.3), [("1 medium", 150)]),
    ("grapes", "Grapes", ["uvas", "uva"], (69, 0.7, 18.1, 0.2), [("1 cup", 150)]),
    ("strawberries", "Strawberries", ["frutillas", "fresas"], (32, 0.7, 7.7, 0.3), [("1 cup", 150)]),
    ("watermelon", "Watermelon", ["sandía"], (30, 0.6, 7.6, 0.2), [("1 slice", 280)]),
    ("melon", "Melon", ["melón"], (34, 0.8, 8.2, 0.2), [("1 slice", 150)]),
    ("pineapple", "Pineapple", ["ananá", "piña"], (50, 0.5, 13.1, 0.1), [("1 slice", 85)]),
    ("mango", "Mango", ["mango"], (60, 0.8, 15.0, 0.4), [("1 mango", 200)]),
    ("kiwi", "Kiwi", ["kiwi"], (61, 1.1, 14.7, 0.5), [("1 kiwi", 75)]),
    ("lemon", "Lemon", ["limón"], (29, 1.1, 9.3, 0.3), [("1 lemon", 60)]),
    ("avocado", "Avocado", ["palta", "aguacate"], (160, 2.0, 8.5, 14.7), [("½ avocado", 100), ("1 avocado", 200)]),
    ("plum", "Plum", ["ciruela"], (46, 0.7, 11.4, 0.3), [("1 plum", 65)]),
    ("blueberries", "Blueberries", ["arándanos"], (57, 0.7, 14.5, 0.3), [("1 cup", 150)]),
    ("cherries", "Cherries", ["cerezas"], (63, 1.1, 16.0, 0.2), [("1 cup", 140)]),
    ("grapefruit", "Grapefruit", ["pomelo"], (42, 0.8, 10.7, 0.1), [("½ grapefruit", 120), ("1 grapefruit", 240)]),
    ("dates", "Dates", ["dátiles"], (282, 2.5, 75.0, 0.4), [("1 date", 8)]),
    ("raisins", "Raisins", ["pasas de uva", "pasas"], (299, 3.1, 79.2, 0.5), [("1 tbsp", 10)]),
    # Vegetables
    ("potato", "Potato", ["papa", "patata"], (77, 2.0, 17.5, 0.1), [("1 medium", 170)]),
    ("sweet-potato", "Sweet potato", ["boniato", "batata"], (86, 1.6, 20.1, 0.1), [("1 medium", 150)]),
    ("tomato", "Tomato", ["tomate"], (18, 0.9, 3.9, 0.2), [("1 medium", 120)]),
    ("lettuce", "Lettuce", ["lechuga"], (15, 1.4, 2.9, 0.2), [("1 cup", 50)]),
    ("carrot", "Carrot", ["zanahoria"], (41, 0.9, 9.6, 0.2), [("1 medium", 60)]),
    ("onion", "Onion", ["cebolla"], (40, 1.1, 9.3, 0.1), [("1 medium", 110)]),
    ("garlic", "Garlic", ["ajo"], (149, 6.4, 33.0, 0.5), [("1 clove", 4)]),
    ("bell-pepper", "Bell pepper", ["morrón", "pimiento"], (26, 1.0, 6.0, 0.3), [("1 medium", 120)]),
    ("cucumber", "Cucumber", ["pepino"], (15, 0.7, 3.6, 0.1), [("1 medium", 200)]),
    ("zucchini", "Zucchini", ["zucchini", "calabacín"], (17, 1.2, 3.1, 0.3), [("1 medium", 200)]),
    ("squash", "Butternut squash", ["zapallo", "calabaza"], (45, 1.0, 11.7, 0.1), [("1 cup", 140)]),
    ("broccoli", "Broccoli", ["brócoli"], (34, 2.8, 6.6, 0.4), [("1 cup", 90)]),
    ("cauliflower", "Cauliflower", ["coliflor"], (25, 1.9, 5.0, 0.3), [("1 cup", 100)]),
    ("spinach", "Spinach", ["espinaca"], (23, 2.9, 3.6, 0.4), [("1 cup", 30)]),
    ("chard", "Chard", ["acelga"], (19, 1.8, 3.7, 0.2), [("1 cup", 36)]),
    ("cabbage", "Cabbage", ["repollo"], (25, 1.3, 5.8, 0.1), [("1 cup", 90)]),
    ("corn", "Sweet corn", ["choclo", "maíz dulce"], (86, 3.3, 19.0, 1.4), [("1 ear", 100)]),
    ("peas", "Green peas", ["arvejas", "guisantes"], (81, 5.4, 14.5, 0.4), [("1 cup", 145)]),
    ("green-beans", "Green beans", ["chauchas", "judías verdes"], (31, 1.8, 7.0, 0.2), [("1 cup", 100)]),
    ("eggplant", "Eggplant", ["berenjena"], (25, 1.0, 5.9, 0.2), [("1 medium", 300)]),
    ("mushrooms", "Mushrooms", ["champiñones", "hongos"], (22, 3.1, 3.3, 0.3), [("1 cup", 70)]),
    ("beetroot", "Beetroot", ["remolacha"], (43, 1.6, 9.6, 0.2), [("1 medium", 80)]),
    ("celery", "Celery", ["apio"], (16, 0.7, 3.0, 0.2), [("1 stalk", 40)]),
    ("leek", "Leek", ["puerro"], (61, 1.5, 14.2, 0.3), [("1 leek", 90)]),
    ("asparagus", "Asparagus", ["espárragos"], (20, 2.2, 3.9, 0.1), [("5 spears", 80)]),
    ("arugula", "Arugula", ["rúcula"], (25, 2.6, 3.7, 0.7), [("1 cup", 20)]),
    # Meat and fish
    ("chicken-breast", "Chicken breast, raw", ["pechuga de pollo"], (120, 22.5, 0, 2.6), [("1 breast", 200)]),
    ("chicken-breast-cooked", "Chicken breast, cooked", ["pechuga de pollo cocida"], (165, 31.0, 0, 3.6), [("1 breast", 150)]),
    ("chicken-thigh", "Chicken thigh, raw, skinless", ["muslo de pollo"], (121, 19.7, 0, 4.1), [("1 thigh", 100)]),
    ("chicken-roast", "Roast chicken, with skin", ["pollo asado"], (239, 27.3, 0, 13.6), [("1 portion", 150), ("1 quarter", 180)]),
    ("beef-mince", "Beef mince 80/20, raw", ["carne picada"], (254, 17.2, 0, 20.0), [("1 patty", 120), ("1 portion", 150)]),
    ("beef-mince-lean", "Beef mince 90/10, raw", ["carne picada magra"], (176, 20.0, 0, 10.0), [("1 patty", 120), ("1 portion", 150)]),
    ("beef-lean", "Beef, lean steak, raw", ["nalga", "cuadril", "bife"], (135, 21.5, 0, 5.0), [("1 steak", 200)]),
    ("beef-ribs", "Beef short ribs, cooked", ["asado de tira", "asado"], (390, 22.0, 0, 33.0), [("1 portion", 150)]),
    ("pork-loin", "Pork loin, raw", ["lomo de cerdo", "bondiola"], (143, 21.0, 0, 6.0), [("1 chop", 150)]),
    ("ham", "Ham, cooked", ["jamón cocido"], (120, 17.0, 2.0, 4.5), [("1 slice", 20)]),
    ("egg", "Egg", ["huevo"], (143, 12.6, 0.7, 9.5), [("1 egg", 50)]),
    ("egg-white", "Egg white", ["clara de huevo"], (52, 10.9, 0.7, 0.2), [("1 white", 33)]),
    ("tuna-water", "Tuna in water, drained", ["atún al natural"], (116, 25.5, 0, 0.8), [("1 can", 120)]),
    ("tuna-oil", "Tuna in oil, drained", ["atún en aceite"], (198, 29.0, 0, 8.2), [("1 can", 120)]),
    ("salmon", "Salmon, raw", ["salmón"], (208, 20.0, 0, 13.0), [("1 fillet", 150)]),
    ("hake", "Hake, raw", ["merluza"], (75, 17.0, 0, 0.8), [("1 fillet", 150)]),
    ("sardines", "Sardines in oil", ["sardinas"], (208, 24.6, 0, 11.5), [("1 can", 90)]),
    ("shrimp", "Shrimp, raw", ["camarones", "langostinos"], (85, 20.0, 0, 0.5), [("1 portion", 100), ("1 shrimp", 12)]),
    ("tofu", "Tofu, firm", ["tofu"], (144, 15.8, 2.8, 8.7), [("1 portion", 100), ("½ block", 150)]),
    # Dairy
    ("milk", "Milk, whole", ["leche entera"], (61, 3.2, 4.8, 3.3), [("1 glass", 250), ("1 splash", 30)], True),
    ("milk-skim", "Milk, skimmed", ["leche descremada"], (35, 3.4, 5.0, 0.1), [("1 glass", 250), ("1 splash", 30)], True),
    ("yogurt", "Yogurt, plain", ["yogur natural"], (61, 3.5, 4.7, 3.3), [("1 cup", 200), ("1 tbsp", 15)]),
    ("greek-yogurt", "Greek yogurt, plain", ["yogur griego"], (97, 9.0, 3.9, 5.0), [("1 cup", 170), ("1 tbsp", 15)]),
    ("greek-yogurt-0", "Greek yogurt, 0% fat", ["yogur griego descremado"], (59, 10.2, 3.6, 0.4), [("1 cup", 170), ("1 tbsp", 15)]),
    ("mozzarella", "Mozzarella", ["muzzarella", "mozzarella"], (300, 22.2, 2.2, 22.4), [("1 slice", 25)]),
    ("gouda", "Gouda / dambo cheese", ["queso dambo", "queso gouda"], (356, 25.0, 2.2, 27.4), [("1 slice", 20)]),
    ("parmesan", "Parmesan", ["queso parmesano", "parmesano"], (392, 35.8, 3.2, 25.8), [("1 tbsp grated", 5)]),
    ("cream-cheese", "Cream cheese", ["queso crema"], (342, 6.0, 4.0, 34.0), [("1 tbsp", 15), ("1 tsp", 5)]),
    ("ricotta", "Ricotta", ["ricota"], (174, 11.3, 3.0, 13.0), [("1 tbsp", 15), ("½ cup", 125)]),
    ("cottage", "Cottage cheese", ["queso cottage"], (98, 11.1, 3.4, 4.3), [("1 tbsp", 15), ("½ cup", 110)]),
    ("butter", "Butter", ["manteca", "mantequilla"], (717, 0.9, 0.1, 81.0), [("1 tsp", 5), ("1 tbsp", 14)]),
    ("cream", "Cream", ["crema de leche", "nata"], (340, 2.8, 2.7, 36.0), [("1 tbsp", 15)]),
    ("whey", "Whey protein powder", ["proteína whey", "proteína en polvo"], (390, 78.0, 8.0, 5.0), [("1 scoop", 30)]),
    # Legumes
    ("lentils", "Lentils, dry", ["lentejas"], (352, 24.6, 63.0, 1.1), [("1 portion", 70), ("1 cup", 190)]),
    ("lentils-cooked", "Lentils, cooked", ["lentejas cocidas"], (116, 9.0, 20.0, 0.4), [("1 cup", 200)]),
    ("chickpeas", "Chickpeas, dry", ["garbanzos"], (378, 20.5, 63.0, 6.0), [("1 portion", 70), ("1 cup", 200)]),
    ("chickpeas-cooked", "Chickpeas, cooked", ["garbanzos cocidos"], (164, 8.9, 27.4, 2.6), [("1 cup", 165)]),
    ("black-beans", "Black beans, cooked", ["porotos negros"], (132, 8.9, 23.7, 0.5), [("1 cup", 170)]),
    # Grains and staples
    ("rice", "White rice, dry", ["arroz blanco", "arroz"], (365, 7.1, 80.0, 0.7), [("1 portion", 75), ("1 cup", 185)]),
    ("rice-cooked", "White rice, cooked", ["arroz cocido"], (130, 2.7, 28.2, 0.3), [("1 cup", 160)]),
    ("brown-rice-cooked", "Brown rice, cooked", ["arroz integral cocido"], (123, 2.7, 25.6, 1.0), [("1 cup", 195)]),
    ("pasta", "Pasta, dry", ["fideos", "pasta seca"], (371, 13.0, 75.0, 1.5), [("1 portion", 80)]),
    ("pasta-cooked", "Pasta, cooked", ["fideos cocidos"], (158, 5.8, 31.0, 0.9), [("1 cup", 140)]),
    ("oats", "Rolled oats", ["avena"], (379, 13.2, 67.7, 6.5), [("½ cup", 40), ("1 tbsp", 10), ("1 cup", 80)]),
    ("bread", "Bread, white", ["pan blanco", "pan flauta", "pan"], (265, 9.0, 49.0, 3.2), [("1 slice", 30)]),
    ("bread-wholemeal", "Bread, wholemeal", ["pan integral"], (252, 12.4, 43.0, 3.5), [("1 slice", 30)]),
    ("flour", "Wheat flour", ["harina de trigo", "harina"], (364, 10.3, 76.0, 1.0), [("1 tbsp", 8), ("1 cup", 120)]),
    ("polenta", "Polenta, dry", ["polenta"], (370, 8.0, 79.0, 1.8), [("1 portion", 70), ("1 cup", 150)]),
    ("quinoa-cooked", "Quinoa, cooked", ["quinoa cocida"], (120, 4.4, 21.3, 1.9), [("1 cup", 185)]),
    ("couscous-cooked", "Couscous, cooked", ["cuscús"], (112, 3.8, 23.2, 0.2), [("1 cup", 160)]),
    ("corn-flakes", "Corn flakes", ["copos de maíz"], (357, 7.5, 84.0, 0.4), [("1 cup", 30)]),
    ("sugar", "Sugar", ["azúcar"], (387, 0, 100.0, 0), [("1 tsp", 4), ("1 tbsp", 12)]),
    ("honey", "Honey", ["miel"], (304, 0.3, 82.4, 0), [("1 tbsp", 21), ("1 tsp", 7)]),
    ("dulce-de-leche", "Dulce de leche", ["dulce de leche"], (315, 6.8, 55.0, 7.4), [("1 tbsp", 20), ("1 tsp", 7)]),
    # Fats, nuts, seeds
    ("olive-oil", "Olive oil", ["aceite de oliva"], (884, 0, 0, 100.0), [("1 tbsp", 14), ("1 tsp", 5)]),
    ("sunflower-oil", "Sunflower oil", ["aceite de girasol"], (884, 0, 0, 100.0), [("1 tbsp", 14), ("1 tsp", 5)]),
    ("peanut-butter", "Peanut butter", ["mantequilla de maní", "pasta de maní"], (588, 25.0, 20.0, 50.0), [("1 tbsp", 16), ("1 tsp", 5)]),
    ("peanuts", "Peanuts", ["maní"], (567, 25.8, 16.1, 49.2), [("1 handful", 30)]),
    ("almonds", "Almonds", ["almendras"], (579, 21.2, 21.6, 49.9), [("1 handful", 30)]),
    ("walnuts", "Walnuts", ["nueces"], (654, 15.2, 13.7, 65.2), [("1 handful", 30)]),
    ("cashews", "Cashews", ["castañas de cajú", "anacardos"], (553, 18.2, 30.2, 43.9), [("1 handful", 30)]),
    ("chia", "Chia seeds", ["semillas de chía", "chía"], (486, 16.5, 42.0, 30.7), [("1 tbsp", 12)]),
    ("mayonnaise", "Mayonnaise", ["mayonesa"], (680, 1.0, 0.6, 75.0), [("1 tbsp", 14), ("1 tsp", 5)]),
    ("dark-chocolate", "Dark chocolate 70%", ["chocolate amargo"], (598, 7.8, 45.9, 42.6), [("1 square", 10)]),
    # Drinks
    ("orange-juice", "Orange juice", ["jugo de naranja"], (45, 0.7, 10.4, 0.2), [("1 glass", 250)], True),
    ("cola", "Cola", ["refresco cola", "cola"], (42, 0, 10.6, 0), [("1 can", 354), ("1 glass", 250)], True),
    ("beer", "Beer", ["cerveza"], (43, 0.5, 3.6, 0), [("1 can", 355), ("1 pint", 473)], True),
    ("wine", "Red wine", ["vino tinto"], (85, 0.1, 2.6, 0), [("1 glass", 150)], True),

    # --- Batch 2 ---
    # Fruit
    ("fig", "Fig", ["higo"], (74, 0.8, 19.2, 0.3), [("1 fig", 50)]),
    ("pomegranate", "Pomegranate", ["granada"], (83, 1.7, 18.7, 1.2), [("½ cup seeds", 85), ("1 medium", 150)]),
    ("papaya", "Papaya", ["papaya", "mamón"], (43, 0.5, 10.8, 0.3), [("1 cup", 145)]),
    ("passion-fruit", "Passion fruit", ["maracuyá", "mburucuyá"], (97, 2.2, 23.4, 0.7), [("1 fruit", 18)]),
    ("apricot", "Apricot", ["damasco", "albaricoque"], (48, 1.4, 11.1, 0.4), [("1 apricot", 35)]),
    ("nectarine", "Nectarine", ["pelón", "nectarina"], (44, 1.1, 10.6, 0.3), [("1 medium", 140)]),
    ("raspberries", "Raspberries", ["frambuesas"], (52, 1.2, 11.9, 0.7), [("1 cup", 125)]),
    ("coconut", "Coconut flesh", ["coco"], (354, 3.3, 15.2, 33.5), [("1 piece", 45), ("1 cup shredded", 80)]),
    ("prunes", "Prunes", ["ciruelas pasas"], (240, 2.2, 63.9, 0.4), [("1 prune", 10)]),
    ("dried-apricots", "Dried apricots", ["orejones"], (241, 3.4, 62.6, 0.5), [("1 piece", 8)]),
    ("lime", "Lime", ["lima"], (30, 0.7, 10.5, 0.2), [("1 lime", 45)]),
    ("quince", "Quince", ["membrillo"], (57, 0.4, 15.3, 0.1), [("1 medium", 90)]),
    ("quince-paste", "Quince paste", ["dulce de membrillo"], (270, 0.3, 67.0, 0.1), [("1 slice", 30)]),
    ("olives", "Olives, green", ["aceitunas"], (145, 1.0, 3.8, 15.3), [("5 olives", 15)]),
    # Vegetables
    ("kale", "Kale", ["kale", "col rizada"], (35, 2.9, 4.4, 1.5), [("1 cup", 20)]),
    ("brussels-sprouts", "Brussels sprouts", ["repollitos de bruselas", "coles de bruselas"], (43, 3.4, 9.0, 0.3), [("1 cup", 90)]),
    ("artichoke", "Artichoke", ["alcaucil", "alcachofa"], (47, 3.3, 10.5, 0.2), [("1 medium", 120)]),
    ("radish", "Radish", ["rabanito", "rábano"], (16, 0.7, 3.4, 0.1), [("1 radish", 10), ("1 cup sliced", 115)]),
    ("red-cabbage", "Red cabbage", ["repollo colorado", "col lombarda"], (31, 1.4, 7.4, 0.2), [("1 cup", 90)]),
    ("spring-onion", "Spring onion", ["cebolla de verdeo", "cebolleta"], (32, 1.8, 7.3, 0.2), [("1 stalk", 15)]),
    ("parsley", "Parsley", ["perejil"], (36, 3.0, 6.3, 0.8), [("1 tbsp", 4)]),
    ("ginger", "Ginger", ["jengibre"], (80, 1.8, 17.8, 0.8), [("1 tsp grated", 2), ("1 tbsp grated", 6)]),
    ("cassava", "Cassava", ["mandioca", "yuca"], (160, 1.4, 38.1, 0.3), [("1 portion", 150), ("1 cup", 200)]),
    ("potato-boiled", "Potato, boiled", ["papa hervida"], (87, 1.9, 20.1, 0.1), [("1 medium", 150)]),
    ("mashed-potato", "Mashed potato", ["puré de papas"], (113, 1.9, 16.8, 4.2), [("1 cup", 210)]),
    ("fries", "French fries", ["papas fritas"], (312, 3.4, 41.0, 15.0), [("1 portion", 120)]),
    ("sweet-potato-baked", "Sweet potato, baked", ["boniato al horno"], (90, 2.0, 20.7, 0.2), [("1 medium", 130)]),
    ("crushed-tomatoes", "Crushed tomatoes, canned", ["tomate triturado", "pulpa de tomate"], (32, 1.6, 7.3, 0.3), [("½ cup", 120), ("1 can", 400)]),
    ("tomato-sauce", "Tomato sauce", ["salsa de tomate"], (50, 1.6, 8.0, 1.5), [("½ cup", 125)]),
    ("ketchup", "Ketchup", ["kétchup"], (101, 1.0, 27.0, 0.1), [("1 tbsp", 15)]),
    ("mustard", "Mustard", ["mostaza"], (66, 4.4, 5.8, 4.0), [("1 tsp", 5)]),
    ("soy-sauce", "Soy sauce", ["salsa de soja"], (53, 8.1, 4.9, 0.6), [("1 tbsp", 16)]),
    # Meat and fish
    ("turkey-breast", "Turkey breast, raw", ["pechuga de pavo"], (111, 24.6, 0, 1.0), [("1 fillet", 150)]),
    ("turkey-slices", "Turkey breast slices", ["fiambre de pavo"], (104, 18.0, 3.5, 2.0), [("1 slice", 20)]),
    ("bacon", "Bacon", ["panceta", "tocino"], (458, 11.6, 0.7, 45.0), [("1 slice", 15)]),
    ("chorizo", "Chorizo", ["chorizo"], (320, 15.0, 1.5, 28.0), [("1 chorizo", 100)]),
    ("morcilla", "Blood sausage", ["morcilla"], (379, 14.6, 1.3, 34.5), [("1 morcilla", 100)]),
    ("salami", "Salami", ["salame"], (400, 22.0, 1.5, 34.0), [("1 slice", 10)]),
    ("frankfurter", "Frankfurter", ["pancho", "salchicha"], (290, 11.0, 3.0, 26.0), [("1 sausage", 50)]),
    ("beef-liver", "Beef liver, raw", ["hígado"], (135, 20.4, 3.9, 3.6), [("1 slice", 85)]),
    ("lamb", "Lamb, raw", ["cordero"], (230, 18.0, 0, 17.0), [("1 chop", 150)]),
    ("pork-ribs", "Pork ribs, raw", ["costilla de cerdo"], (277, 15.5, 0, 23.4), [("1 portion", 150)]),
    ("chicken-wings", "Chicken wings, raw", ["alitas de pollo"], (191, 17.5, 0, 12.9), [("1 wing", 35)]),
    ("chicken-drumstick", "Chicken drumstick, raw", ["pata de pollo"], (161, 18.1, 0, 9.2), [("1 drumstick", 110)]),
    ("beef-steak-cooked", "Beef steak, grilled", ["bife a la plancha", "carne asada"], (205, 29.0, 0, 9.5), [("1 steak", 150)]),
    ("beef-mince-cooked", "Beef mince, cooked", ["carne picada cocida"], (272, 26.0, 0, 18.0), [("1 portion", 120), ("1 cup", 140)]),
    ("milanesa", "Beef milanesa, fried", ["milanesa"], (260, 18.0, 14.0, 15.0), [("1 milanesa", 150)]),
    ("salmon-cooked", "Salmon, cooked", ["salmón cocido"], (206, 22.0, 0, 12.4), [("1 fillet", 140)]),
    ("cod", "Cod, raw", ["bacalao"], (82, 17.8, 0, 0.7), [("1 fillet", 150)]),
    ("tilapia", "Tilapia, raw", ["tilapia"], (96, 20.1, 0, 1.7), [("1 fillet", 150)]),
    ("squid", "Squid, raw", ["calamar"], (92, 15.6, 3.1, 1.4), [("1 portion", 150)]),
    ("mussels", "Mussels", ["mejillones"], (86, 11.9, 3.7, 2.2), [("1 cup", 150)]),
    ("fried-egg", "Fried egg", ["huevo frito"], (196, 13.6, 0.8, 14.8), [("1 egg", 46)]),
    ("tempeh", "Tempeh", ["tempeh"], (192, 20.3, 7.6, 10.8), [("1 portion", 100)]),
    # Dairy
    ("milk-semi", "Milk, semi-skimmed", ["leche semidescremada"], (46, 3.3, 4.8, 1.5), [("1 glass", 250), ("1 splash", 30)], True),
    ("drinking-yogurt", "Drinking yogurt", ["yogur bebible"], (75, 2.8, 12.0, 1.6), [("1 glass", 200)], True),
    ("provolone", "Provolone", ["provolone"], (351, 25.6, 2.1, 26.6), [("1 slice", 28)]),
    ("queso-colonia", "Queso colonia", ["queso colonia"], (380, 27.0, 1.0, 30.0), [("1 slice", 20)]),
    ("cheddar", "Cheddar", ["cheddar"], (403, 24.9, 1.3, 33.1), [("1 slice", 20)]),
    ("feta", "Feta", ["queso feta"], (264, 14.2, 4.1, 21.3), [("1 tbsp", 15), ("1 portion", 30)]),
    ("condensed-milk", "Condensed milk", ["leche condensada"], (321, 7.9, 54.4, 8.7), [("1 tbsp", 20)]),
    ("ice-cream", "Ice cream, vanilla", ["helado de vainilla", "helado"], (207, 3.5, 23.6, 11.0), [("1 scoop", 65)]),
    # Grains, bread, baked and prepared
    ("rice-cakes", "Rice cakes", ["galletas de arroz"], (387, 8.2, 81.5, 2.8), [("1 cake", 9)]),
    ("crackers", "Water crackers", ["galletas de agua"], (430, 10.0, 72.0, 10.0), [("1 cracker", 7)]),
    ("croissant", "Croissant", ["medialuna", "croissant"], (406, 8.2, 45.8, 21.0), [("1 croissant", 55)]),
    ("burger-bun", "Hamburger bun", ["pan de hamburguesa"], (279, 9.5, 49.0, 4.3), [("1 bun", 50)]),
    ("tortilla", "Flour tortilla", ["tortilla de trigo"], (304, 8.0, 50.0, 8.0), [("1 tortilla", 45)]),
    ("pizza", "Pizza, cheese", ["pizza"], (266, 11.4, 33.0, 10.0), [("1 slice", 110)]),
    ("empanada", "Beef empanada", ["empanada de carne"], (290, 11.0, 27.0, 15.0), [("1 empanada", 110)]),
    ("gnocchi", "Gnocchi, cooked", ["ñoquis"], (150, 3.5, 32.0, 0.6), [("1 portion", 250)]),
    ("granola", "Granola", ["granola"], (471, 10.0, 64.0, 20.0), [("½ cup", 50)]),
    ("porridge", "Porridge, with water", ["avena cocida", "porridge"], (71, 2.5, 12.0, 1.5), [("1 bowl", 250)]),
    ("popcorn", "Popcorn", ["pop", "palomitas de maíz"], (387, 13.0, 78.0, 4.5), [("1 cup", 8)]),
    ("cornstarch", "Cornstarch", ["maicena", "almidón de maíz"], (381, 0.3, 91.0, 0.1), [("1 tbsp", 8), ("1 tsp", 3)]),
    ("breadcrumbs", "Breadcrumbs", ["pan rallado"], (395, 13.0, 72.0, 5.3), [("1 tbsp", 7), ("½ cup", 55)]),
    ("jam", "Jam", ["mermelada"], (278, 0.4, 69.0, 0.1), [("1 tbsp", 20)]),
    ("cocoa", "Cocoa powder", ["cacao en polvo"], (228, 19.6, 57.9, 13.7), [("1 tbsp", 5)]),
    ("milk-chocolate", "Milk chocolate", ["chocolate con leche"], (535, 7.7, 59.4, 29.7), [("1 square", 10)]),
    ("cookies", "Sweet biscuits", ["galletitas dulces"], (470, 6.0, 68.0, 19.0), [("1 biscuit", 10)]),
    ("alfajor", "Alfajor", ["alfajor"], (420, 5.0, 62.0, 17.0), [("1 alfajor", 50)]),
    ("potato-chips", "Potato chips", ["papas chips"], (536, 7.0, 53.0, 35.0), [("1 bag", 45)]),
    # Legumes
    ("kidney-beans", "Kidney beans, cooked", ["porotos rojos"], (127, 8.7, 22.8, 0.5), [("1 cup", 177)]),
    ("white-beans", "White beans, cooked", ["porotos blancos", "porotos manteca"], (139, 9.7, 25.1, 0.4), [("1 cup", 180)]),
    ("hummus", "Hummus", ["hummus"], (166, 7.9, 14.3, 9.6), [("1 tbsp", 15)]),
    # Nuts and seeds
    ("sunflower-seeds", "Sunflower seeds", ["semillas de girasol"], (584, 20.8, 20.0, 51.5), [("1 tbsp", 9)]),
    ("pumpkin-seeds", "Pumpkin seeds", ["semillas de zapallo", "semillas de calabaza"], (559, 30.2, 10.7, 49.0), [("1 tbsp", 9)]),
    ("flaxseed", "Flaxseed", ["semillas de lino", "linaza"], (534, 18.3, 28.9, 42.2), [("1 tbsp", 10)]),
    ("sesame", "Sesame seeds", ["semillas de sésamo"], (573, 17.7, 23.4, 49.7), [("1 tbsp", 9)]),
    ("hazelnuts", "Hazelnuts", ["avellanas"], (628, 15.0, 16.7, 60.8), [("1 handful", 30)]),
    ("pistachios", "Pistachios", ["pistachos"], (560, 20.2, 27.2, 45.3), [("1 handful", 30)]),
    ("brazil-nuts", "Brazil nuts", ["castañas de pará", "nueces de brasil"], (659, 14.3, 11.7, 67.1), [("1 nut", 5)]),
    # Drinks
    ("apple-juice", "Apple juice", ["jugo de manzana"], (46, 0.1, 11.3, 0.1), [("1 glass", 250)], True),
    ("cola-zero", "Cola, zero sugar", ["cola zero", "refresco light"], (0, 0, 0, 0), [("1 can", 354), ("1 glass", 250)], True),
    ("coffee", "Coffee, black", ["café"], (2, 0.1, 0, 0), [("1 cup", 240)], True),
    ("tea", "Tea", ["té"], (1, 0, 0.3, 0), [("1 cup", 240)], True),
    ("white-wine", "White wine", ["vino blanco"], (82, 0.1, 2.6, 0), [("1 glass", 150)], True),
    ("whisky", "Whisky", ["whisky"], (250, 0, 0, 0), [("1 shot", 40)], True),
    ("vodka", "Vodka", ["vodka"], (231, 0, 0, 0), [("1 shot", 40)], True),
    ("almond-milk", "Almond milk, unsweetened", ["leche de almendras"], (15, 0.5, 0.3, 1.1), [("1 glass", 250), ("1 splash", 30)], True),
    ("soy-milk", "Soy milk", ["leche de soja"], (43, 3.3, 2.9, 1.8), [("1 glass", 250), ("1 splash", 30)], True),
    ("oat-milk", "Oat milk", ["leche de avena", "bebida de avena"], (46, 1.0, 6.7, 1.5), [("1 glass", 250), ("1 splash", 30)], True),
]

EXCLUDE = {"chips", "dried", "deshidratad", "seco", "seca", "juice", "jugo", "zumo", "sauce", "salsa", "flavour",
           "flavor", "sabor", "cake", "torta", "bar", "barra", "candy", "caramelo", "jam", "mermelada", "puree",
           "smoothie", "yogurt", "yogur", "snack", "galleta", "cookie", "helado", "ice", "baby", "bebé", "drink",
           "bebida", "powder", "polvo", "pie", "tarta", "muffin", "soup", "sopa", "cream", "crema", "mix", "chocolate"}


# OFF's median is wrong for these (oils labelled per 100 ml, sweetened yogurts mixed in).
FORCE_REF = {"olive-oil", "sunflower-oil", "yogurt", "milk-semi", "almond-milk"}


def norm(s):
    s = unicodedata.normalize("NFKD", s.lower())
    return "".join(c for c in s if not unicodedata.combining(c))


def search(q):
    url = "https://search.openfoodfacts.org/search?" + urllib.parse.urlencode(
        {"q": q, "page_size": 60, "fields": "product_name,nutriments"})
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    for attempt in range(3):
        try:
            with urllib.request.urlopen(req, timeout=20) as r:
                return json.load(r).get("hits", [])
        except Exception as e:
            print(f"  retry {q!r}: {e}", file=sys.stderr)
            time.sleep(3 * (attempt + 1))
    return []


def clean(hit, names):
    name = norm(hit.get("product_name") or "").strip()
    if not name:
        return None
    words = name.replace(",", " ").split()
    for n in names:
        nw = n.split()
        allowed = set(norm(n).split())
        extra = [w for w in words if w not in allowed]
        bad = any(any(w.startswith(x) for x in EXCLUDE) for w in extra)
        if name.startswith(norm(n)) and len(words) <= len(nw) + 2 and not bad:
            break
    else:
        return None
    nu = hit.get("nutriments") or {}
    try:
        k = nu.get("energy-kcal_100g")
        vals = (float(k), float(nu["proteins_100g"]), float(nu["carbohydrates_100g"]), float(nu["fat_100g"]))
    except (KeyError, TypeError, ValueError):
        return None
    if vals[0] <= 0 or vals[0] > 900 or any(v < 0 or v > 100 for v in vals[1:]):
        return None
    return vals


def close(a, b):
    return abs(a - b) <= max(15, 0.15 * b)


# Nothing to average for these: the values are fixed (zero-sugar drinks, plain coffee and tea, spirits).
FIXED = {"cola-zero", "coffee", "tea", "whisky", "vodka"}


def main():
    out, report = [], []
    for i, row in enumerate(F):
        if i and i % BATCH == 0:
            print(f"-- batch done ({i}/{len(F)}), pausing", file=sys.stderr)
            time.sleep(PAUSE)
        fid, en, es, ref, servings = row[:5]
        ml = len(row) > 5 and row[5]
        base = en.split(",")[0].split("/")[0].strip()
        names = [norm(base)] + [norm(x) for x in es]
        names = [n for n in names if n]
        vals = []
        for q in [base] + es[:1]:
            for h in search(q):
                v = clean(h, names)
                if v:
                    vals.append(v)
        if len(vals) >= 3:
            med = tuple(round(statistics.median(v[j] for v in vals), 1) for j in range(4))
            ok = close(med[0], ref[0]) and abs(med[1] - ref[1]) <= max(2, 0.25 * ref[1]) and abs(med[3] - ref[3]) <= max(2, 0.25 * ref[3])
        else:
            med, ok = None, False
        ok = ok and fid not in FORCE_REF and fid not in FIXED
        use, src = (med, "off") if ok else (ref, "ref")
        report.append(f"{fid:24} {src:3} n={len(vals):3}  off={med}  ref={ref}")
        print(report[-1], file=sys.stderr)
        kcal, p, c, f = use
        out.append({
            "id": f"g:{fid}", "name": en, "aliases": es, "ml": bool(ml),
            "kcal": round(kcal), "p": p, "c": c, "f": f,
            "servings": [{"label": l, "grams": g} for l, g in servings],
            "source": "generic",
        })
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    n_off = sum(1 for r in report if " off " in r)
    print(f"wrote {len(out)} foods to {OUT} ({n_off} from Open Food Facts, {len(out) - n_off} from reference)", file=sys.stderr)


if __name__ == "__main__":
    main()
