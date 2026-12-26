param (
    [Parameter(Mandatory=$true)]
    [string]$ImagePath
)

try {
    [Windows.Media.Ocr.OcrEngine, Windows.Foundation.Metadata, ContentType = WindowsRuntime] | Out-Null
    [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation.Metadata, ContentType = WindowsRuntime] | Out-Null
    [Windows.Storage.StorageFile, Windows.Foundation.Metadata, ContentType = WindowsRuntime] | Out-Null

    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $asTaskGeneric = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { 
        $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' 
    }[0]

    function Await($asyncOp, $type) {
        $method = $asTaskGeneric.MakeGenericMethod($type)
        $netTask = $method.Invoke($null, @($asyncOp))
        $netTask.Wait(-1) | Out-Null
        return $netTask.Result
    }

    $file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync((Resolve-Path $ImagePath).Path)) ([Windows.Storage.StorageFile])
    $stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
    $decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
    $bitmap = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])

    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
    if ($engine -eq $null) {
        $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new('en-US'))
    }

    $result = Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])

    $imgW = [float]$bitmap.PixelWidth
    $imgH = [float]$bitmap.PixelHeight

    $output = @{
        width = $imgW
        height = $imgH
        lines = @()
    }

    foreach ($line in $result.Lines) {
        $cleanLineText = ($line.Text -replace "[\x00-\x1F]", " ").Trim()
        $lineObj = @{
            text = $cleanLineText
            words = @()
        }
        foreach ($w in $line.Words) {
            $cleanWordText = ($w.Text -replace "[\x00-\x1F]", " ").Trim()
            if ($cleanWordText.Length -gt 0) {
                $lineObj.words += @{
                    text = $cleanWordText
                    x = [float]$w.BoundingRect.X
                    y = [float]$w.BoundingRect.Y
                    w = [float]$w.BoundingRect.Width
                    h = [float]$w.BoundingRect.Height
                }
            }
        }
        $output.lines += $lineObj
    }

    $output | ConvertTo-Json -Depth 5 -Compress
} catch {
    Write-Error $_.Exception.Message
}
