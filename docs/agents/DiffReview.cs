// mOne adapter v1. A local rule-based reviewer with no model or network.
// Build with the .NET Framework C# compiler. See ../agent-adapters.zh-CN.md.
using System;
using System.Collections.Generic;
using System.Text;
using System.Web.Script.Serialization;

class DiffReview
{
    static int Main()
    {
        Console.InputEncoding = new UTF8Encoding(false);
        Console.OutputEncoding = new UTF8Encoding(false);
        var json = new JavaScriptSerializer();
        var input = json.Deserialize<Dictionary<string, object>>(Console.In.ReadToEnd());
        if (Convert.ToInt32(input["version"]) != 1 || (string)input["role"] != "review") return 2;
        var data = (Dictionary<string, object>)input["handoff"];
        var issues = new List<string>();
        var file = "";
        bool inHunk = false;
        foreach (var raw in ((string)data["diff"]).Split('\n'))
        {
            var line = raw.TrimEnd('\r');
            if (line.StartsWith("diff --git ")) inHunk = false;
            if (!inHunk && line.StartsWith("+++ ")) file = line.Substring(4);
            if (line.StartsWith("@@ ")) inHunk = true;
            if (!inHunk || !line.StartsWith("+")) continue;
            var text = line.Substring(1);
            if (text.StartsWith("<<<<<<< ") || text.StartsWith(">>>>>>> ") || text == "=======")
                issues.Add(file + " · Possible unresolved merge marker");
            if (text.EndsWith(" ") || text.EndsWith("\t"))
                issues.Add(file + " · Trailing whitespace");
            if (issues.Count >= 10) break;
        }
        // An empty list does not establish functional correctness.
        var summary = issues.Count > 0
            ? "CHANGES_REQUESTED\n" + string.Join("\n", issues)
            : "No merge markers or trailing whitespace found in added lines. Check behavior manually.";
        Console.Write(json.Serialize(new { version = 1, text = summary }));
        return 0;
    }
}
