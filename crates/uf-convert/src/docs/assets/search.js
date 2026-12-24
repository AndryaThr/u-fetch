(function () {
  var node = document.getElementById("search-index");
  var index = node ? JSON.parse(node.textContent) : [];
  var input = document.getElementById("search");
  var results = document.getElementById("search-results");
  if (!input || !results) return;
  input.addEventListener("input", function () {
    var words = input.value.toLowerCase().trim().split(/\s+/).filter(Boolean);
    results.innerHTML = "";
    if (!words.length) return;
    var found = index
      .filter(function (item) {
        var hay = (item.title + " " + item.section + " " + item.text).toLowerCase();
        return words.every(function (word) {
          return hay.indexOf(word) >= 0;
        });
      })
      .slice(0, 40);
    found.forEach(function (item) {
      var li = document.createElement("li");
      var a = document.createElement("a");
      a.href = "#" + item.id;
      a.textContent = item.title;
      li.appendChild(a);
      results.appendChild(li);
    });
  });
})();
