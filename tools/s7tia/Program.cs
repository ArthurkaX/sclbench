using System;
using System.IO;
using System.Text;

namespace S7Tia
{
    static class Program
    {
        [STAThread]
        static int Main()
        {
            var utf8 = new UTF8Encoding(false);
            Console.InputEncoding = utf8;
            Console.OutputEncoding = utf8;
            using (var input = new StreamReader(Console.OpenStandardInput(), utf8))
            using (var output = new StreamWriter(Console.OpenStandardOutput(), utf8) { AutoFlush = true })
            using (var backend = new OpennessBackend())
            {
                var server = new Server(backend, input, output);
                return server.Run();
            }
        }
    }
}
