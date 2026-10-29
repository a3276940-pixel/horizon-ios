#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import "FileListViewController.h"

// Section 0 is a single "Import" row: control maps from Files (Pojav, Amethyst or
// PojavLauncher Android layouts, gamepad mappings) are copied into the list's folder.
#define IMPORT_SECTION 0

@interface FileListViewController ()<UIDocumentPickerDelegate> {
}

@property(nonatomic) NSMutableArray *fileList;

@end

@implementation FileListViewController

- (void)viewDidLoad {
    [super viewDidLoad];
    [self reloadFileList];
    [self.tableView setSeparatorStyle:UITableViewCellSeparatorStyleSingleLine];
}

- (void)reloadFileList {
    if (self.fileList == nil) {
        self.fileList = [NSMutableArray array];
    } else {
        [self.fileList removeAllObjects];
    }

    // List files
    NSFileManager *fm = [NSFileManager defaultManager];
    NSArray *files = [fm contentsOfDirectoryAtPath:self.listPath error:nil];
    for(NSString *file in files) {
        NSString *path = [self.listPath stringByAppendingPathComponent:file];
        BOOL isDir = NO;
        [fm fileExistsAtPath:path isDirectory:(&isDir)];
        if(!isDir && [file hasSuffix:@".json"]) {
            [self.fileList addObject:[file stringByDeletingPathExtension]];
        }
    }
    [self.fileList sortUsingSelector:@selector(localizedCaseInsensitiveCompare:)];
}

- (NSInteger)numberOfSectionsInTableView:(UITableView *)tableView {
    return 2;
}

- (NSInteger)tableView:(UITableView *)tableView numberOfRowsInSection:(NSInteger)section
{
    return section == IMPORT_SECTION ? 1 : self.fileList.count;
}

- (BOOL)tableView:(UITableView *)tableView canEditRowAtIndexPath:(NSIndexPath *)indexPath {
    return indexPath.section != IMPORT_SECTION;
}

- (void)importFiles {
    UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
        initForOpeningContentTypes:@[UTTypeJSON, UTTypeText, UTTypeData] asCopy:YES];
    picker.allowsMultipleSelection = YES;
    picker.delegate = self;
    [self presentViewController:picker animated:YES completion:nil];
}

- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    NSFileManager *fm = NSFileManager.defaultManager;
    [fm createDirectoryAtPath:self.listPath withIntermediateDirectories:YES attributes:nil error:nil];
    for (NSURL *url in urls) {
        NSString *name = url.lastPathComponent;
        if (![name.pathExtension.lowercaseString isEqualToString:@"json"]) {
            name = [name.stringByDeletingPathExtension stringByAppendingPathExtension:@"json"];
        }
        NSString *dest = [self.listPath stringByAppendingPathComponent:name];
        [fm removeItemAtPath:dest error:nil];
        NSError *error;
        if (![fm copyItemAtPath:url.path toPath:dest error:&error]) {
            NSLog(@"[Controls] Could not import %@: %@", url.path, error);
        }
    }
    [self reloadFileList];
    [self.tableView reloadData];
}

- (UITableViewCell *)tableView:(UITableView *)tableView cellForRowAtIndexPath:(NSIndexPath *)indexPath
{
    UITableViewCell *cell = [tableView dequeueReusableCellWithIdentifier:@"cell"];

    if (cell == nil) {
        cell = [[UITableViewCell alloc] initWithStyle:UITableViewCellStyleDefault reuseIdentifier:@"cell"];
    }

    if (indexPath.section == IMPORT_SECTION) {
        cell.textLabel.text = @"Import from Files…";
        cell.imageView.image = [UIImage systemImageNamed:@"square.and.arrow.down"];
    } else {
        cell.textLabel.text = [self.fileList objectAtIndex:indexPath.row];
        cell.imageView.image = nil;
    }
    return cell;
}

- (void)tableView:(UITableView *)tableView didSelectRowAtIndexPath:(NSIndexPath *)indexPath {
    if (indexPath.section == IMPORT_SECTION) {
        [tableView deselectRowAtIndexPath:indexPath animated:YES];
        [self importFiles];
        return;
    }
    [self dismissViewControllerAnimated:YES completion:nil];

    self.whenItemSelected(self.fileList [indexPath.row]);
}

- (void)tableView:(UITableView *)tableView commitEditingStyle:(UITableViewCellEditingStyle)editingStyle forRowAtIndexPath:(NSIndexPath *)indexPath {
    if (editingStyle == UITableViewCellEditingStyleDelete) {
        NSString *str = [self.fileList objectAtIndex:indexPath.row];
        NSFileManager *fm = [NSFileManager defaultManager];
        NSString *path = [NSString stringWithFormat:@"%@/%@.json", self.listPath, str];
        if (self.whenDelete != nil) {
            self.whenDelete(path);
        }
        [fm removeItemAtPath:path error:nil];
        [self.fileList removeObjectAtIndex:indexPath.row];
        [tableView deleteRowsAtIndexPaths:@[indexPath] withRowAnimation:UITableViewRowAnimationFade];
    }
}

@end
